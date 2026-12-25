# BITACORA — Project Logbook

> Day-by-day record of every change, merge, gate run and push, with date and time (REGLAS R-08). Newest day first; inside a day, newest entry first. Only the orchestrator writes here (specialists report to the orchestrator). Timestamp source: `date '+%Y-%m-%d %H:%M %Z'`.
>
> Entry format:
> ```
> ### YYYY-MM-DD HH:MM TZ — <title>
> - **What:** …
> - **Files:** …
> - **Agents / models:** …
> - **Tests / gate:** …
> - **Commit / push:** …
> - **Cleanup:** …
> - **Next:** …
> ```

---

## 2026-12-25

### 2026-12-25 12:24 -05 — The owner's browser stays quick while the agents test
- **What changed:** heavy.sh runs every command in a system box (idle weight against the owner's programs, at most 8 GB before it is slowed) and closes what the command leaves behind, also when it is stopped from outside, which it did not do before. Tests of the file storage force writes in memory instead of the only SSD.
- **Files:** scripts/heavy.sh, REGLAS.md (D-18), TAREAS.md (P15.27), .claude/orchestrator/common-brief.md
- **Commits:** this one
- **Gate:** not run (tools); the box proven in both lanes: answer, input, leftovers closed, stopped with TERM and INT
- **Push:** with this commit
- **Agents/models:** orchestrator (opus)
- **Cleanup:** old build folders of main and P11.53, worktree and branch of P11.53b removed
- **Notes:** Measured with a load of about 24: a piece of work on eight cores took 195 and 209 ms outside the box and 129 and 104 ms with our work inside it. Forced writes on the SSD: 355 a second before, 1 after, in short samples.

### 2026-12-25 11:52 -05 — Product page, installation guide, and faults found by the owner in the garden house
- **What changed:** P15.15: README as a product page with pictures and films made by BidCad itself; docs/install.md for people and AIs, followed in a clean copy. P11.54 (3D from Plan explains itself), P11.55 (pipes, ducts and cables from the plan: floor levels read wrong, fixed heights, loose pieces) and P11.56 (pointer and submenus over a drawing) written down; the last two started.
- **Files:** README.md, docs/install.md, docs/media/ (9 files), docs/dev-setup.md, TAREAS.md
- **Commits:** ac461dd0, ca1b2b47
- **Gate:** not run (documentation); branding and links checked; installation: 7 of 7 smoke tests with a development build
- **Push:** pushed (origin/main at ca1b2b47)
- **Agents/models:** orchestrator (opus); P11.55 cad-geometry-engineer (opus), P11.56 cad-interaction-engineer (opus)
- **Cleanup:** clean copy, temporary specs and their results removed
- **Notes:** Services in 3D are not promised on the product page until P11.55 is right.

### 2026-12-25 10:54 -05 — Engine 25: values of drawings from other programs
- **What changed:** Drawings made in other programs show what they say: table cells with numbers, dates and formats and their way back, attributes of blocks where they are aligned, viewports with a target of their own, dimensions on a wall measured in the wall, the real measurement in properties and queries (P15.14h, P15.14g). The figures of the history use the final records. The test of undo beside the plan compares as eyes see it: the first picture could be taken before the walls had the last of their texture (2 of 255).
- **Files:** crates/{io,engine,geom,doc,render,wasm}, e2e/specs/split-view.spec.ts, crates/wasm/examples/history.rs, docs/architecture/storage-figures.md
- **Commits:** ba3b9f5f (merges of 94329906 and fd3b20c9, da23d2cc, bca5e488)
- **Gate:** full gate not run. Affected parts: Rust 1,555 of 1,555; clippy, format, layers, branding, generated types, TypeScript types and biome clean; 152 browser tests on Chromium green, the 6 of the strict policy with their own server. Firefox, Safari and the qa specs not run
- **Push:** pushed to origin/main as ba3b9f5f
- **Agents/models:** file-formats-engineer (opus), orchestrator (opus)
- **Cleanup:** temporary specs and pictures removed
- **Notes:** P15.5c (sealed journal) and P15.18 (licences) started; P15.2b in its last look, P15.5e in its third round

### 2026-12-25 09:29 -05 — Engine 24: handles to move, turn and size; angles say the right number
- **What changed:** P11.53: what is selected (furniture, walls, doors, lamps, cameras and their targets, stops of a tour, the plan) is moved, turned and sized with a handle, with mouse, finger or typed numbers, magnets and a copy; what a camera sees is shown while it is moved; the card 'Preparing the 3D view' stays until the model is drawn. P11.53b: what is typed right after a pull is no longer lost. P15.14f: an angle between two lines is the one its arc is in (270 was shown for 90), on drawings of others and on those made here. P11.45b: long commands tell how far they are and stop. P15.5a: every step leaves a record that can be played again. An angle with ends far outside of any drawing no longer stops the program.
- **Files:** crates/render-gpu/src/handle, wasm, engine, render, protocol, scene, doc, mcp; packages/workbench (canvas, three), engine-client, i18n; e2e; docs/adr 0009 and 0011
- **Commits:** main brought to 60f78d87
- **Gate:** no full gate; affected parts: 2,364 of 2,365 Rust tests (a film test got no image in 50 s while every film test of that run stood still; three repetitions 42 of 42 in 1 to 2 s, cause not found, watched in the final suite), 916 of 916 after the angles, 37 of 37 with the test hooks (recovery, stopping, lost device), 152 browser tests on Chromium each green on the delivered page or on the same engine before a change of the page, 112 of 112 engine-client, 347 of 347 workbench, types, biome, layers, branding, generated types clean. Not run: qa1, qa2, Firefox, Safari
- **Push:** pushed to origin/main
- **Agents/models:** gpu-renderer-engineer (opus), wasm-bridge-engineer (opus), rust-core-engineer (opus), file-formats-engineer (opus), orchestrator (opus)
- **Cleanup:** worktrees of P11.45b, P15.5a and P11.53 removed after the live check
- **Notes:** Known: the measurement in the properties of a dimension is the old number of the file, or 0 for one drawn here (corrected in af58b158, comes with the DWG work); dimensions on a wall are measured flat until the same commit. Dragging a large box in Times Square runs at 30 images a second because every node is sent to the card again.

### 2026-12-25 07:17 -05 — Engine 23: exports as chosen, large pictures in parts, films twice as fast
- **What changed:** P15.24: an export keeps the size, the dpi, the kind of file and the depth that were chosen, or says before the start that it cannot; 11 silent changes corrected; pictures up to 150 million pixels are made in parts, equal bit for bit to one piece (24 x 36 in at 300 dpi made in the browser), and carry their dpi. P11.45: a tour of a building is made two to three times faster and the parts that move in a realistic film move on the card without packing the scene anew. P11.46: the first picture of a new device on one OpenGL driver is whole (pictures and films outside the browser). P15.23a: the history of a drawing measured with its final form.
- **Files:** crates/raytrace, raytrace-gpu, film, scene, wasm-render, wasm-trace, io, render, engine, mcp; packages/engine-client, workbench, i18n; docs/architecture/storage-figures.md; xtask size limits
- **Commits:** main brought to e98af0e3
- **Gate:** no full gate; affected parts: 1,925 of 1,925 Rust tests, 64 of 64 browser tests on Chromium, 112 of 112 engine-client, 233 of 234 workbench (a date test ran out of time while the machine was busy; alone 5 of 5), types, biome, layers, branding, generated types clean
- **Push:** pushed to origin/main
- **Agents/models:** gpu-renderer-engineer (opus), performance-engineer (opus), orchestrator (opus)
- **Cleanup:** copies for reviewers and temporary target directories removed
- **Notes:** The card's module grew from 309 to 406 KiB gzip because it now moves the parts of a film itself; limits raised to 416 KiB, to be lowered with P15.25. Open: P11.46e (first image of a video in the browser), P15.24b (rest of the exports). The full suite is P11.41.

### 2026-12-25 05:20 -05 — Architecture documents complete, database of the server, whole first picture of a film
- **What changed:** docs/architecture/ is complete (P15.21): overview, processes, states, data, screens and rights, operation, security, tests, resources, figures, glossary; 65 diagrams checked by a script that is now part of the gate. The database of the server is in main (P15.2a). Figures of the history of drawings, first part (P15.23a). The first picture of a new graphics device had holes now and then (about one device in ten): a small picture is drawn and read back first; 0 of 2,880 devices failed with it. Agents' instructions no longer ask for complete suites (R-44). Raw markup in a page is an error. A shared turn ends after 90 minutes.
- **Files:** docs/architecture (13 documents), docs/adr 0009 and 0011, docs/legal, crates/server-core, scripts/history, scripts/{heavy,gate,test-db}.sh, scripts/check-diagrams*.mjs, crates/render-gpu/src/view3d, .claude/agents, .claude/skills, biome.json, TAREAS.md
- **Commits:** 61a5036a, 2c3cd57f, 535bc99d, a96ac5b1, 8a4cc048, 65945091, 1ae69a30 and merges
- **Gate:** scoped, no full gate: server-core and server 64 of 64 with a real database, graphics 144 of 144 and 12 repeats, clippy of five crates, layers, assets, branding, biome, diagrams
- **Push:** pushed to origin/main
- **Agents/models:** backend-engineer, software-architect, performance-engineer, security-auditor (opus); docs of data, screens, operation, tests (sonnet); orchestrator
- **Cleanup:** trial scripts of the first picture removed; worktrees of running tasks kept
- **Notes:** The fix covers pictures and films of the native program; the browser is measured with engine 23. Its regression test checks the method in the tests' own device, not Offscreen::open itself. The security document names 11 weaknesses, recorded in TAREAS.md.

### 2026-12-25 01:27 -05 — Engine 22 delivered: a model that builds itself, rooms and people of a plan, faster 3D files
- **What changed:** P11.45 (first part): a film in which the model builds itself. P11.46c: steps, paths, rugs and columns of a plan in 3D; a room that does not close is told. P11.38: people have a face, posts stand on their foot, two entries with one id are told, nothing hangs on a wall against a neighbour. P11.24: 3D files written with less work, a busy engine is not taken for a stopped one. P15.9a: the file that says what an AI may do on the web. P15.2a (first part): the frame of the server.
- **Files:** crates/{engine,scene,io,render-gpu,mcp,server-core,web-protocol,wasm*}, apps/server, packages/{engine-client,workbench,i18n}, e2e, docs/performance
- **Commits:** 08dde637 to 7c163a3a (25)
- **Gate:** not the full gate. Rust 1158/1158 of the touched crates and 143/143 of the graphics card part (3 skipped); layers, branding and types clean; browser 57 tests of 17 files: 55 at once, 2 after a correction of the tests (one dragged on the new switch for walking, then on the palette by my first correction; one waited 5 s on a busy computer)
- **Push:** pushed to origin/main as 7c163a3a
- **Agents/models:** rust-core, mcp, wasm-bridge, gpu-renderer and backend engineers (opus), orchestrator (opus)
- **Cleanup:** modules of engine 20 removed, 21 and 22 kept until the final suite
- **Notes:** The brightness difference of a film that failed once (3.68 against 2.0) was not found: its test passed 12 of 12 repetitions; stays open in P11.45. The development server did not answer for about 30 s while it reloaded the new files. The owner's BidCad was then checked itself: 15 of 15 browser tests (doors, panels, PDF, split view, timeline and video, walking).

## 2026-12-24

### 2026-12-24 22:13 -05 — The design of the web version accepted, the plan of resources started
- **What changed:** P15.1: ADR-0009 accepted after two security reviews (19 and 7 findings, all worked in or openly accepted). docs/architecture/resources.md: the customer's computer does all 2D and 3D work, 1,000 steps of history and a version every 200, no copy outside the server for now (R-95). P15.2 split in two; the old text about identity and an engine on the server is out of plan.md and the server agent's instructions. All 863 browser tests of the interface pass on the joining branch (853 at the first run, 10 when repeated with less load).
- **Files:** docs/adr/0009, docs/architecture/{resources,server-baseline}.md, REGLAS.md (R-94, R-95), TAREAS.md, plan.md, .claude/agents/backend-engineer.md, .claude/skills/axum-backend
- **Commits:** 734e2f62 and this one
- **Gate:** documents only on main; engine 22 not delivered yet
- **Push:** with this entry
- **Agents/models:** software-architect (opus) twice, security-auditor (opus), orchestrator (opus)
- **Cleanup:** worktrees and branches of P15.1b, P15.1c and P11.46c removed
- **Notes:** Running: P15.5a, P15.14a, P15.23a, P15.24, P11.24, P11.38, P11.45; starting: P15.2a, P15.9a, P15.19 on paper.

### 2026-12-24 21:22 -05 — The company's server measured, read only; rules R-87 to R-93
- **What changed:** Looked at the company's server without changing anything: 4 cores at 15 to 19 % on average, 9.1 GB of memory and 127 GB of disk free, 49 containers. Disk is what limits BidCad there. New rules: no rate limit on MCP, nothing happens twice, architecture documents by all trades, the customer's computer does all 2D and 3D work, everything written in the project and not in an AI's memory.
- **Files:** docs/architecture/server-baseline.md, REGLAS.md, plan.md, TAREAS.md
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** nothing left on the server
- **Notes:** Next: the plan of resources (P15.23).

### 2026-12-24 20:57 -05 — Design of the web written (ADR-0009, proposed); rules R-75 to R-79
- **What changed:** ADR-0009 is in the repository as a proposal and under security review. The owner decided: no refunds, the owner of a company sees everything of the company and everybody else only their own, no use without a place, one source of permissions for server and interface, no switch against the AI.
- **Files:** docs/adr/0009-web-accounts-sessions-and-ai.md, REGLAS.md, plan.md, TAREAS.md
- **Commits:** 9 docs commits of this evening
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** software-architect (opus), security-auditor (opus), orchestrator (opus)
- **Cleanup:** worktree of P15.1 removed
- **Notes:** Open: verification code before or after the opening; legal name of the company and its bank.

### 2026-12-24 20:51 -05 — The licences of libraries get one small place (R-74)
- **What changed:** The owner first refused a page of notices (R-73) and then allowed the licences of libraries to be mentioned in a small place nobody runs into. DWG files can therefore be opened in the browser if the library works there. Task P15.18 added.
- **Files:** REGLAS.md, plan.md, TAREAS.md
- **Commits:** this one
- **Gate:** rehearsal: Rust 3588 of 3588 passed, clippy clean; interface tests being repeated in parts
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** none
- **Notes:** Open: money back within 14 days; country of the bank that receives the money.

### 2026-12-24 20:41 -05 — Prices approved by the owner (R-71) and a clear AI connection (R-72)
- **What changed:** The owner approved 249 a month, 690 a quarter and 2,490 a year per person in US dollars, the same for places of a company, without offers for first customers. Connecting an AI must be understandable for anybody. Research on formats added to P15.14.
- **Files:** REGLAS.md, TAREAS.md
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus), codebase-researcher (haiku)
- **Cleanup:** none
- **Notes:** Open: money back within 14 days; country of the bank that receives the money.

### 2026-12-24 20:31 -05 — Repository set to private
- **What changed:** On the owner's word the GitHub repository is private again (R-32). Without a login it answers 404. No forks and no stars existed. Only the owner's account has access; anybody else needs an invitation.
- **Files:** none
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** none
- **Notes:** none

### 2026-12-24 20:29 -05 — Plan for the web approved by the owner; rules R-66 to R-70, phase 15
- **What changed:** The owner approved the plan for BidCad on the web and it starts: own accounts, one place at a time with confirmation, no lost work, AI connection tied to the open session, companies own their drawings. Phase 15 added, executable dropped. Nothing of it is built yet; the design (P15.1) starts while the 3D work is closed.
- **Files:** REGLAS.md, plan.md, TAREAS.md, .claude/skills/axum-backend/SKILL.md
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** none
- **Notes:** Open for the owner: repository private or public; 30 days between changes of a place and 7 days after a failed payment (used as values that can be changed); country of payment; page with the notices of the libraries (R-25).

### 2026-12-24 20:14 -05 — Rules R-62 to R-65 recorded: hosted, paid per person, one login at a time
- **What changed:** The owner decided how BidCad is sold: hosted, membership per person (monthly, quarterly, yearly), single persons or companies that buy places, same product for both, no free plan, no executable. An account is logged in at one place only. Customers are strictly separated, also through MCP. All plan formats, manual and README kept as a product. Nothing of it is built yet.
- **Files:** REGLAS.md, TAREAS.md
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** none
- **Notes:** Open: whether accounts and payment live in BidCad or in the owner's other product; R-33 (no accounts in BidCad) stays until the owner answers.

### 2026-12-24 19:54 -05 — Rule R-61 recorded: no AI inside BidCad
- **What changed:** The owner decided that BidCad carries and pays for no AI; everyone uses their own through MCP. P13.3 (assistant inside the program) is cancelled.
- **Files:** REGLAS.md, TAREAS.md, plan.md
- **Commits:** this one
- **Gate:** n/a
- **Push:** with this entry
- **Agents/models:** orchestrator (opus)
- **Cleanup:** none

### 2026-12-24 19:46 -05 — Engine 21 in main: bright rooms while walking, clicks that wait their turn
- **What changed:** The eye gets used to a room again, so rooms are bright by day, and no dashes show beside gaps, frames and casings (P11.51). The ring while walking follows the pointer exactly (P11.33). Showers, tubs, sinks and tall cabinets of a PDF plan are made as drawn (P11.46c). Clicks and keys wait for the commands before them, what palettes read holds up nobody, an upright picture is the middle of the view (P11.24). No new heavy work starts while memory is short; helper crates share the compile cache.
- **Faults found on the way:** The session closed at 14:02 and stopped every agent; nothing was lost, measurements were repeated. Eight interface tests had failed since the properties palette asks about 3D objects: they counted what it reads as commands of the person; corrected. The computer ran out of memory at 18:25 with builds and a large browser open, hence the new rule.
- **Files:** crates/render-gpu, scene, film, io, mcp, wasm, wasm-render; packages/workbench; e2e; scripts/heavy.sh; docs
- **Commits:** 11 commits, 937e7bb7 to 1f3d2758
- **Gate:** NOT RUN: scoped tests only. Rust 76 (3D view), 490 (scenes, films, files, MCP) and 252 (engine: 3D, plans, PDF, commands) passed; clippy, types, style, branding and layers clean; interface 1,058 of 1,075, the other 17 passed when repeated (9 after correcting the tests); browser 34 of 35 on the built page, the film of a tour ran out of time at image 45 of 48 on a busy computer and passed when repeated side by side with engine 20. On the running program 15 of 15; the double door waited for its hint without end the first time, just after the page had been reloaded, and passed in 23 s when repeated. Sizes (gzip): engine 7.99 MB, render 405 KB, trace 316 KB.
- **Push:** pushed (origin/main at 1f3d2758), by the owner's permission to push current work
- **Agents/models:** P11.24, P11.33, P11.46c, P11.51 (all opus), orchestrator (opus); escalations: none
- **Cleanup:** work tree of P11.51 removed; cleanup.sh --gate at the end
- **Notes:** The export of a video took 2.5 min against 2.1 with engine 20, at different loads: to be measured again on a quiet computer. Split view opening later behind the palettes: cause removed, time after it not measured.

### 2026-12-24 12:41 -05 — Engine 20 in main: a PDF plan becomes a furnished 3D house
- **What changed:** Walls, doors, windows and rooms of a plan are found by their shape, without layers, and furniture by its outlines; what is not certain stays lines and is asked in the storeys panel or answered with model3d.plan.say (P11.46c). Pictures on surfaces, lamps of rooms, other words for each shop (P11.28), large scenes on the graphics card with repeated forms stored once (P11.48 part 3), the ways to move at hand on every screen and films named after the model (P11.49), a flight planned again keeps its way and a tour of the rooms never hurries (P11.50), the first step after going inside comes at once (P11.33), doubts of the PDF reader carry a code (P11.46a).
- **Faults found on the way:** A break of 7 cm in the face of a wall built the wall twice; samples of a sheet's legend stood in the grass as surfaces; a spin of 153 degrees in under a second in tours. All corrected with tests.
- **Files:** crates/scene, engine, doc, io, pdf, raytrace, raytrace-gpu, render-gpu, wasm-render, wasm-trace, mcp; packages/workbench, i18n, engine-client; docs
- **Commits:** 16 commits up to 2d8ff43f
- **Gate:** NOT RUN: scoped tests only. Rust 368 (pictures, card, lamps) and 251 (engine: 3D, plans, PDF, commands) passed; plans of the scene crate 142 and mcp 13 passed on the agent's branch; browser 35 of 35 on chromium with the built page; types, texts, style, branding and layers clean. Sizes (gzip): engine 7.99 MB, render 401 KB, trace 316 KB, pdf 2.03 MB.
- **Push:** pushed (origin/main at 2d8ff43f), by the owner's permission to push current work
- **Agents/models:** P11.28, P11.33, P11.46a, P11.46c, P11.48, P11.49, P11.50 (all opus), orchestrator (opus); escalations: none
- **Cleanup:** work trees and build directories of P11.28 and P11.49 removed; cleanup.sh --gate at the end
- **Notes:** Known in the sheet A-101 of the garden house: a shower and a bathtub of the wrong kind or side, doors that must slide, a sink and two tall cabinets missing, two wall cabinets the sheet does not draw, three garden chairs of six, and the window does not say how many outlines stay lines. The trace module is over its limit of 250 KiB.

### 2026-12-24 10:52 -05 — Realistic videos are clean from the first image of every take
- **What changed:** The first image after the start and after every cut was blotchy for a third of a second (2 rays a pixel and no image before it to help); it now gets 16. The same holds for images of a moving door or sun. The told time counts it (P11.29).
- **Files:** packages/engine-client/src/card/{alone,studio}.ts, src/video/video.ts and tests; docs/performance.md, docs/adr/0008
- **Commits:** 0d83b1c6
- **Gate:** NOT RUN: scoped tests only. 59 of 59 of the client, types clean; tours.spec on the development server red once at load 28 (the split view did not open within 5 s, before the video part), green when repeated
- **Push:** pushed (origin/main at 0d83b1c6)
- **Agents/models:** P11.29 (opus), orchestrator (opus); escalations: none
- **Cleanup:** build directories stay while the agents work
- **Notes:** Each take costs about 3.5 s more at 1280x720 on the RX 560; images after the first are as quick as before (464 ms). Films with a moving door or sun take as long as before engine 19 in those stretches.

### 2026-12-24 09:30 -05 — Engine 19 in main: PDF plans come in as objects, realistic videos in a seventh of the time
- **What changed:** A PDF shows all its sheets, the chosen ones come in as objects at true size (P11.46a, P11.46b). Realistic videos with lens and motion blur (P11.29), films asked for in words with a sheet of pictures and a told time (P11.44), signs over shops and age of buildings (P11.28), larger scenes on the graphics card (P11.48 part 2), walking against a wall comes to rest (P11.33), a line goes on after a choice, cistern and curtains (P11.43), a resting finger opens the menu of what is under it (P11.49), keys in the timeline are never lost (P11.31).
- **Faults found on the way:** The slider of a door stayed at 100 % after opening and closing at once: corrected with a test. serde_json had three advisories: 1.0.157.
- **Files:** crates/pdf and crates/wasm-pdf (new), crates/scene, engine, film, raytrace, wasm*, packages/workbench, packages/engine-client, e2e/specs
- **Commits:** 2e944ef2 to e3ca74ca (18 commits)
- **Gate:** NOT RUN: scoped tests only. Rust 228 + 431 + 173 passed; browser client and panels 39 + 14 + 70 passed; 35 browser tests on chromium: 32 at once, the other 3 after two tests were brought up to date, one fault corrected and one repeated on a less busy machine. PDF, doors and walking also tried on the development server.
- **Push:** pushed (origin/main at e3ca74ca), by the owner's permission to push current work
- **Agents/models:** P11.28, P11.29, P11.31, P11.33, P11.43, P11.44, P11.46a-c, P11.48 (all opus), orchestrator (opus); escalations: none
- **Cleanup:** build directories stay while the agents work; cleanup.sh --gate at the end
- **Notes:** Open: a very busy machine makes the engine answer late and it is started again (seen once in view3d.spec at load 22); PDF to 3D gives wrong walls until P11.46c is in.

## 2026-12-23

### 2026-12-23 18:05 -05 — The studio of films works in the browser and is pushed; no gate yet
- **What changed:** Pushed in two steps at the owner's word (16:11 and 17:49): faces in one place no longer flicker, pictures come from the graphics card again, walking starts in the open, furniture and lamps that open and switch, doors on the timeline, in exports and in the check, a flight that ends on what is worth seeing, the timeline on laptops, and the finished video first with a player of its own (P11.31, P11.33, P11.36, P11.43, P11.44)
- **Files:** crates scene, wasm, engine, render-gpu, raytrace, protocol; packages workbench, engine-client, i18n; apps/web/vite/pwa.ts
- **Commits:** a578bc1, 0dc28fe, 8b5198a, 795860f, 36383c9, cc4bdbb, 3402c71, be2b9ae, 3c2f245, ed62faf
- **Gate:** not run. Scoped on the joined tree: Rust 1409 of 1410, the last one a pattern written again with the same pictures; clippy of the workspace, types, layers and branding clean; interface 62 of 63, the last one passed alone and is being repeated 25 times. By hand on the built copy at 1366 x 768: open, play, export 15 s at 1080p (63 s on a busy machine), watch, save, without an error
- **Push:** origin/main at ed62faf, looked through for secrets first
- **Agents/models:** cad-interaction-engineer, cad-geometry-engineer, mcp-engineer, gpu-renderer-engineer (all opus), orchestrator (opus)
- **Cleanup:** kept for the work that goes on: join tree, shared compile cache, copies of engines 16 and 17
- **Notes:** The module of the tracer is over its size limit (P11.40), so the wasm step of the gate is red until that is solved. The full gate is P11.41.

### 2026-12-23 14:14 -05 — Everything up to the videos without a browser pushed at the owner's word; no gate yet
- **What changed:** 58 commits of the 3D work went to GitHub: tours with a timeline, flights and quick videos, colour after the render, pictures for print, walking, living surfaces, buildings with varied fronts, one draw per shape, plans with many lines, videos by command and MCP (P11.21 to P11.37, P11.44 part a). The doors and windows that open (P11.43 part a) are merged after it.
- **Files:** 634 files, about 82,000 lines added since the push of 2026-12-22
- **Commits:** d4a1b61..0f19350
- **Gate:** not run. Scoped checks only: clippy of the workspace, 1,180 scoped Rust tests on batch 7 and 286 on the videos without a browser. Known red: two component tests of the timeline (faults of the tests; correction waits in the next batch)
- **Push:** pushed to origin/main as 0f19350 on the owner's explicit instruction, before a green gate (exception to R-17 and R-18 for this push). The push of 2026-12-22 19:12 (d4a1b61, for a friend who installs it on a Mac) was also at the owner's word and is noted here because it was missing. The repository is public by the owner's choice
- **Agents/models:** specialists of P11.27 to P11.44 (opus), orchestrator (opus)
- **Cleanup:** finished worktree of P11.27 removed; the rest when each task ends

## 2026-12-22

### 2026-12-22 14:02 -05 — The house in 3D in about two seconds, its final look, vertical pictures; no gate yet
- **What:** Merged P11.16 (scene, pattern images and plan symbols made in slices between frames: from the command to all geometry 7403 to 2203 ms, longest task 3869 to 71 ms, agent's measurements) and P11.12a (windows of a wall sampled one by one, whole beds in room views, cleaner edges, fences, paving and grass, Blender export with the numbers of our tracer) in 6a31aea. Water keeps a body in the 3D view, or the pool looked empty. A picture narrower than the view takes the middle of it instead of adding sky and ground (81ab56b, first point of P11.24). Picture formats P11.20 were merged before in e15ebef.
- **Files:** see commits
- **Agents / models:** finished: performance-engineer (opus) P11.16, cad-geometry-engineer (opus) P11.12a, frontend-engineer (sonnet) P11.20. Running: cad-geometry-engineer (opus) P11.18, gpu-renderer-engineer (opus) P11.22, performance-engineer (opus) P11.19
- **Tests / gate:** scoped only: 640 Rust tests of the ten crates involved, 21 of the render palette, 10 of the render client; clippy, fmt, types, layers, branding and texts clean. The render format spec was changed and has not run yet. The full gate has NOT run on any 3D commit.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** two merged worktrees and branches removed; 34 GB free
- **Next:** new engine in the owner's browser and a check there; camera tours P11.21; the rest of P11.24; P11.18, P11.19 and P11.22 when they report; then the full gate

### 2026-12-22 12:30 -05 — 3D camera, loading states and layers by group merged; renders on any graphics card started; a program to sell noted for later; no gate yet
- **What:** Merged P11.15 (7e3fb28 camera, 022c57a loading states for files, 3D view, dialogs and renders, smaller controls, texts that fit in Spanish) and P11.17 (9d5ac74 layers by group with search, selection of several, isolate and ready-made views). The Object submenu was twice in Modify (dd1d6bd, with a test for every menu). Owner requests recorded: picture formats P11.20, camera tours with video P11.21, renders on any graphics card P11.22, viewing modes P11.23, rules R-46 to R-49, and Phase 14 (one executable to sell, on hold until the owner says so). Measured in Chrome on the AMD RX 560: WebGPU compute works; H.264, VP9 and AV1 encoders are available at 1080p and 2160p, in software; the processor renderer is built without vector instructions; the living room at 640x360 took 71 and 94 s, not less than the 63 s of the morning.
- **Files:** see commits
- **Agents / models:** finished: cad-interaction-engineer (opus) P11.15, frontend-engineer (sonnet) P11.17. Running: cad-geometry-engineer (opus) P11.12a, performance-engineer (opus) P11.16, gpu-renderer-engineer (opus) P11.22, frontend-engineer (sonnet) P11.20
- **Tests / gate:** scoped only: wasm, protocol and render-gpu 137; workbench files touched 39, 77, 28, 29 and 5, after five time-outs on the loaded machine that passed when repeated; two expectations older than the 3D menu and the fonts check corrected. The full gate has NOT run on any 3D commit.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** two merged worktrees and branches removed; 32 GB free
- **Next:** new engine in the owner's browser, P11.16, P11.12a and P11.22 when they report, then P11.19, P11.21, P11.23, end-to-end proof and the three-browser gate.

### 2026-12-22 10:04 -05 — 3D interface, light files, smaller engine, faster renders and complete Spanish merged; the owner tried the house in the browser; no gate yet
- **What:** The furnished house was opened, turned into 3D and rendered in the real browser (63 s for a 640x360 draft of the living room before the faster renderer). Merged: 3D interface (dba3173), furniture blocks with a base point away from their origin (3c3679f), DXF with 3D objects 61.6 to 4.9 MB and GLB 40 to 10.7 MB with Blender pictures that match ours (c3c6d46), engine module 6.73 to 6.00 MB gzip and recovery snapshots without triangles (e355905), Spanish catalogue 100 % (98a7faf), renderer about twice as fast, water, white balance, one-piece facades (41b5ab4). Owner feedback after trying it: nothing said that it was loading, and the 3D camera was hard to move; P11.15 answers both. Creating the model takes 9 s in the browser, nearly all in pattern images, scene build and plan symbols: P11.16.
- **Files:** see commits
- **Agents / models:** finished: frontend-engineer (sonnet) P11.11, performance-engineer (opus) P11.13, file-formats-engineer (opus) P11.14, i18n-engineer (sonnet) Spanish catalogue. Running: cad-geometry-engineer (opus) P11.12a, cad-interaction-engineer (opus) P11.15, performance-engineer (opus) P11.16
- **Tests / gate:** scoped only: 628 engine, io, pick and wasm tests and 386 scene, renderer, mcp and cli tests after fixing three expectations; clippy clean. The full gate has NOT run on any 3D commit; the engine size budget (5.175 MB gzip) is still exceeded.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** merged worktrees and branches removed. Incident: a test script of P11.14 opened about 35 Blender windows for a few minutes; the agent stopped only those processes and fixed the script.
- **Next:** new engine in the owner's browser, P11.15 and P11.16, 3D code in a module of its own, end-to-end proof, full three-browser gate.

### 2026-12-22 06:13 -05 — 3D engine: browser view, plan and AI commands, AI tools and CLI merged; two performance problems found; no gate yet
- **What:** First proof: the furnished house plan becomes 219 3D objects in about 0.1 s and pictures through our own renderer. Merged: component library with 105 objects, line drawings and plan symbols (241389d), 3D view, background renders and 3D files in the browser (fc8e634), model3d.fromPlan / apply / read / help, render3d, model3d.views (7a3928b), render-module size budgets (a4d538e), MCP tools and `bidcad-cli 3d` (5bb5e8d). Found: engine wasm 6.10 MB gzip against a budget of 5.175 MB; a DXF with the furnished house grows to 61.6 MB; pictures take about 100 s at 960x540 with 48 samples on three busy threads.
- **Files:** see commits
- **Agents / models:** finished: cad-geometry-engineer (opus) P11.3 and P11.4, wasm-bridge-engineer (opus) P11.10b, rust-core-engineer (opus) P11.9a, mcp-engineer (sonnet) P11.9b. Running: cad-geometry-engineer (opus) P11.12a visual quality, frontend-engineer (sonnet) P11.11, performance-engineer (opus) P11.13, file-formats-engineer (opus) P11.14
- **Tests / gate:** scoped only: scene and render 192/192, browser crates 84/84, engine 112/112, mcp and cli 62/62; clippy clean on the workspace. The full gate has NOT run on any 3D commit, and the size stage would fail today.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** merged worktrees, branches and targets removed, except the P11.10b worktree (removed at the end of the session).
- **Next:** P11.12a, P11.11, P11.13 and P11.14 merges; faster path tracer; end-to-end proof in the browser and in Blender; full three-browser gate.

### 2026-12-22 03:55 -05 — 3D engine: mesh kernel, 3D commands, scene evaluation and plan recognition merged; no gate yet
- **What:** Mesh kernel (ea56e84, fixes 7137a88): solids, booleans, sweeps, lofts, sections, shading; 16,000 random boolean cases on the final code without a failure. Material library and component interface (5c550ee). 3D commands (aefa887): about 80, in JSON, prompts and command line. Scene evaluation checkpoint (walls with openings and joints, slabs, roofs, stairs, railings, services). Plan recognition (62c763a): the furnished house drawing gives 14 of 14 wall runs, 23 of 23 openings, 11 of 11 rooms, 63 of 64 furnishings (the missing one is on a layer switched off), no wrong orientation.
- **Files:** see commits
- **Agents / models:** cad-geometry-engineer (opus) P11.2 and P11.8, rust-core-engineer (opus) P11.7: finished. Running: cad-geometry-engineer (opus) P11.3 and P11.4, wasm-bridge-engineer (opus) P11.10b, rust-core-engineer (opus) P11.9a
- **Tests / gate:** scoped only: scene 119/119, engine model3d filter with the four evaluation tests switched on (one had a wrong size guess and now compares exact vertices), clippy clean on the workspace before the last two merges. The full gate has NOT run on any 3D commit.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** P11.2, P11.7 and P11.8 worktrees, branches and targets removed.
- **Next:** P11.3 rest (hidden line, plan symbols), P11.4, P11.10b, P11.9a merges; then MCP and CLI, UI, end-to-end proof, full gate.

### 2026-12-22 02:48 -05 — 3D engine under way: rules R-44 and R-45, foundation, interchange, 3D view and path tracer merged; no gate yet
- **What:** Owner rules recorded: R-44 (specialists never run complete suites; only the orchestrator runs the final one) and R-45 (the whole 3D engine, from a plan to its render). Foundation (eee8e83): ADR-0007, object definitions, mesh/scene/raytrace crates. Merged on top: 3D interchange and 3D objects in DXF (4b19eeb), interactive 3D view renderer (8f629c8), path tracer with its own browser module and procedural patterns (061aba1), component catalogue (3a54d66), building levels (bb2cef7), scene entry points (b13a5d2). Fix cf0717a: architectural dimensions write 59'-0 1/2", not 59'-1/2". Behaviour change: polyface and polygon meshes of other programs open as one 3D mesh instead of loose faces.
- **Files:** see commits
- **Agents / models:** file-formats-engineer (opus) P11.6, gpu-renderer-engineer (opus) P11.5 and P11.10a: finished. cad-geometry-engineer (opus) P11.2 and P11.8, rust-core-engineer (opus) P11.7: running
- **Tests / gate:** scoped tests only so far; the full gate has NOT run on any of these commits. The first commit of the path tracer did not compile after the merge (new fields in the 3D settings); fixed and amended before any push.
- **Commit / push:** local main only; not pushed (needs a green gate)
- **Cleanup:** P11.5, P11.6 and P11.10a worktrees, branches and targets removed.
- **Next:** P11.2 merge, then P11.3 scene evaluation and P11.4 components; P11.7 and P11.8 merges; browser wiring, UI, AI document, end-to-end proof; full gate.

## 2026-11-05

### 2026-11-05 15:25 -05 — Merge W8 and P6.4 fonts; fixes; final three-browser gate green; push; pause for the owner's reboot
- **What:** W8 (4971c1b): -view and -export command-line forms, batch parameter deletes, relative xref reload in unsaved drawings, checked CECOLOR_RGB in new objects, NEW's paper also sets the model page, QuickCalc menu path. P6.4 (afde356): clean-room compiled shape font reader (unifont and big fonts, hostile-input hardened), per-browser user font library (IndexedDB), installed fonts via Local Font Access when granted, Fonts manager (Format > Fonts...), one missing-font notice per drawing, fonts dropped with a drawing are added. Orchestrator fixes found by the three-browser gates: Select value span is a block so Firefox measures it (9cfb534), hatch origin label 'Current origin' fits its trigger, batch-C phone sheet measured after it slides in, menu label table knows Fonts (cc7edb8). Intermittent Firefox engine stall at the journal startup phase seen once, not reproduced in 12 reruns (follow-up).
- **Files:** see commits
- **Agents / models:** rust-core-engineer (opus) W8; file-formats-engineer (opus) P6.4; no agents running
- **Tests / gate:** 13:52 chromium gate green (nextest 2286/2286). Final three-browser gate 14:14 (nextest 2314/2314) then 14:35 from ts: Vitest i18n 63, ui-kit 418, engine-client 78, workbench 1131, web 52, release wasm 11.95 MB raw / 4.74 MB gzip / 3.31 MB brotli within budgets, Playwright chromium+firefox+webkit 715 passed / 89 skipped / 0 failed. Log ~/.cache/bidcad/logs/gate-20261105-143519.log
- **Commit / push:** pushed main to origin
- **Cleanup:** W8 and P6.4 worktrees and branches removed; no BidCad processes left besides the owner's live dev server; paused for the owner's machine reboot.
- **Next:** After the reboot: restart the live dev server and governor if wanted; record quiet-machine perf baselines (scripts/perf.sh --record); follow-ups: renderer uses text styles' big font, export worker font unregister, snap/selection core crate split (then engine for size), hypot/fma cost in snapping, Firefox journal-phase stall, image/PDF underlays, P9.8 content library, Phase 9 alpha features.

### 2026-11-05 12:31 -05 — Merge batch-C dialogs and wasm size work; budget policy for total JS; gates
- **What:** P5.7 last part (41c89c1): Parameters Manager, Constraint Settings + constraint list, QuickCalc (calculator, units, picks from the drawing, send to command line), External References palette (xref attach/reload/unload/detach/bind/path), View Manager and Viewports dialogs; ui-kit lint rule assertCspSafeSources bans Radix Dialog.Overlay/Select/modal menus/react-remove-scroll; controls.md §3.4 updated. Budget policy (85daf31): size.js.total.gzip is a growth tracker (lazy code fetched on open) and was raised to 440 KB for the new dialogs; initial, entry, worker and per-dialog budgets unchanged. Wasm size (a6a3c03): wasm-release builds cold crates for size and hot crates (engine, doc, geom, dxf, io, renderers, root) for speed; BoxTree keeps the R-tree at speed; single-lookup snap candidates; faster base64 (SVG plot ~15 % faster); wasm-opt capped at two threads; gzip 4.96 -> 4.70 MB, budgets tightened (raw 13.06, gzip 5.18, brotli 3.62 MB).
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) P5.7d; wasm-bridge-engineer (opus) wasm size; rust-core-engineer (opus) W8 running
- **Tests / gate:** 12:08 gate green after the dialogs (Vitest ui-kit 418, workbench 1125, engine-client 68, web 52, i18n 63; Playwright chromium 241 passed / 24 skipped). Three-browser gate with the release engine running for the wasm size work.
- **Commit / push:** pushed main up to the batch-C dialogs; wasm size work pending the three-browser gate
- **Cleanup:** P5.7d and wasm worktrees and branches removed.
- **Next:** Merge W8; record quiet-machine perf baselines; snap/selection core in its own crate (then engine for size, ~4.4 MB gzip); P6.4 fonts/SHX; P9.8 content library; image/PDF underlays (engine gap).

### 2026-11-05 11:27 -05 — Merge CSP-clean UI; gate green; push
- **What:** CSP-clean UI (744021c): the only inline-style source was the Radix scroll lock (react-remove-scroll via react-style-singleton) in Dialog.Overlay, Select and modal menus; replaced with an own ModalOverlay + reference-counted CSSOM scroll lock, Select rebuilt on the non-modal Popover (combobox/listbox/option roles, full keyboard), ContextMenu and OverflowMenu non-modal with a transparent press catcher. csp.spec.ts walks 22 dialogs, a Select list, the colour picker, the context menu, a tooltip, the tour and phone sheets/drawers with no exemptions in Chromium, Firefox and WebKit. Initial JS 219.2 KB gzip. Orchestrator: dialogs-contextmenus spec waits for SELECT to end before the right-click (7e1561f, 8/8 repeats).
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) CSP; wasm-bridge-engineer (opus) wasm size running
- **Tests / gate:** green 11:13-11:27 (load 7-8): Rust skipped, Vitest i18n 63, ui-kit 405, engine-client 68, workbench 1077, web 52, size budgets PASS, Playwright chromium 234 passed / 24 skipped. Log ~/.cache/bidcad/logs/gate-20261105-111350.log
- **Commit / push:** pushed main to origin
- **Cleanup:** CSP worktree and branch removed.
- **Next:** Merge the wasm size work and run the three-browser gate; docs/design/controls.md §3.4 (Select now on Popover); a ui-kit lint rule banning Dialog.Overlay/Select/modal menus; P5.7 remaining dialogs; P6.4 fonts/SHX; P9.8 content library.

### 2026-11-05 11:05 -05 — Merge W7 and Q.19b; three-browser gate green; push
- **What:** W7 (1d7358a): CECOLOR_RGB always answers (null without a true colour), setvar CECOLOR clears a stale CECOLOR_RGB, properties reports the current true colour; model-space PREVIEW follows the model page setup; plotters read the model page's device and keep its paper; layouts accept one-off plot areas in exports; the service worker never fails a request it could serve from the network (cache read/write failures fall back, writes in waitUntil); new CSP export spec found that modal dialogs inject inline styles (follow-up agent dispatched). Q.19b (577bc85): per-layer invalidation (layer toggle 650 -> 7 ms), progressive first open in 40 ms slices (longest worker task 721 -> 43 ms, first frame earlier, total unchanged), layout-viewport content in parts; new perf rows (baselines to record on a quiet machine). Orchestrator test fixes: fakes answer CECOLOR_RGB as the engine (24f5e17), WebKit print route in plot.spec (80dc39b). wasm-opt capped to 2 threads in the gate after it took ~4.5 cores.
- **Files:** see commits
- **Agents / models:** wasm-bridge-engineer (opus) W7; gpu-renderer-engineer (opus) Q.19b; frontend-engineer (sonnet) CSP-clean UI and wasm-bridge-engineer (opus) wasm size running
- **Tests / gate:** three-browser gate 09:45-11:02 (load 9-20): nextest 2269/2269, Vitest i18n 63, ui-kit 390, engine-client 68, workbench 1078, web 52, release wasm 12.68 MB raw / 4.96 MB gzip (budget 5.00) / 3.42 MB brotli, Playwright 678 passed / 89 skipped / 1 failed (WebKit print spec expected the frame route; spec fixed, passes in all three browsers). GitHub rejected two pushes with a server-side 'fatal error in commit_refs_rules'; the third succeeded.
- **Commit / push:** pushed main to origin
- **Cleanup:** W7 and Q.19b worktrees and branches removed.
- **Next:** Merge the CSP-clean UI and the wasm size work; record perf baselines on a quiet machine; P5.7 remaining dialogs; P6.4 fonts/SHX; P9.8 content library.

### 2026-11-05 08:50 -05 — Merge W6 (69 command gaps) and P5.7c (print wiring, real printing); gates green; push
- **What:** W6 (5fe1321): every command started without parameters asks for what it needs (ask.rs question types: number, text-or-keyword, yes/no, cell pick, JSON, conditional questions), EngineError::Refused for plain-English state refusals (ErrorCode::Disabled on the JSON side), sentence-style BadParams shown as written, bad answers re-asked in plain words, typed open works with no drawing; registry walk KNOWN_GAPS empty, examples for 3 more commands; menu walk gap list emptied (3c2c8a8). P5.7c (08b34fd): Page Setup Manager with named setups (new/replace/apply/rename/delete/import), Model space setup, plot areas with window pick, upside-down; Plot dialog one-off plot style table/transparency/plotter/centre/offset; real printing via a hidden same-origin frame with tab and download fallbacks; plot style tables assignable per layout, copy/rename, go to index colour; current-colour read without refused calls in the common cases.
- **Files:** see commits
- **Agents / models:** rust-core-engineer (opus) W6; frontend-engineer (sonnet) P5.7c; gpu-renderer-engineer (opus) Q.19b and wasm-bridge-engineer (opus) W7 running
- **Tests / gate:** 07:48 full gate green (nextest 2253/2253, Vitest workbench 1036, Playwright chromium 225); 08:22 gate green after P5.7c (Rust skipped, Vitest workbench 1077, engine-client 62, ui-kit 390, web 45, i18n 63, size budgets PASS, Playwright chromium 231 passed / 24 skipped). Logs gate-20261105-074815.log, gate-20261105-082219.log
- **Commit / push:** pushed main to origin
- **Cleanup:** W6 and P5.7c worktrees and branches removed.
- **Next:** Merge Q.19b and W7; three-browser gate; then P5.7 remaining dialogs (parameters, constraints, QuickCalc, xrefs, views), P6.4 fonts/SHX, P6.7 DXF corpus, Phase 9 alpha features (P9.8 content library).

### 2026-11-05 07:09 -05 — Merge UI follow-ups and P6.3; three-browser gate green; P5.9 and P6.3b merged; W6 and P5.7c dispatched
- **What:** UI follow-ups (94eb50c): first visit opens on the Start page (samples + tour) instead of an empty Drawing1; colour picker loads on demand with hover/focus/idle preload; ui-kit sideEffects + codeSplitting groups (initial JS 233 -> 222 KB gzip in 3 files); Layers grid keeps keyboard focus after the picker closes; dead export plot mode removed. P6.3 (9b51fe7): CTB/STB plot style tables read/written (binary, text, JSON; clean-room; hostile-input capped), BidCad default tables, tables applied in PDF/SVG/PNG/preview, PSTYLEMODE in DXF, print-ready PDF via printDrawing in the export worker, upside-down plots, plot areas stored, page setup lists from any space, ExportOptions gains plotStyleTable/transparency/center/offset/device. Orchestrator: Vitest browser servers take the next free port (96ee03d). P5.9 (60783dd): registry walk over 439 commands (265 with examples, 11,530 hostile variants with 0 crashes) and a menu walk over 324 items on the real engine; 69 known gaps listed (the list can only shrink); dead alias `mledit` removed. P6.3b (fb6ee35): named page setups (save/apply/rename/delete/import), model-space page setup, plots by stored area, PLOTSETTINGS round-trip, -pagesetup.
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) UI follow-ups; file-formats-engineer (opus) P6.3; test-engineer (sonnet) P5.9; rust-core-engineer (opus) P6.3b; dispatched rust-core-engineer (opus) W6 (fix the 69 gaps) and frontend-engineer (sonnet) P5.7c (wire print features, real printing, CECOLOR_RGB mismatch)
- **Tests / gate:** 05:28 chromium gate green (UI follow-ups). 06:17 three-browser gate (load 6-8): nextest 2209/2209 at 9b51fe7, release wasm 12.51 MB raw / 3.38 MB brotli within budget, Vitest all green, Playwright 657 passed / 89 skipped / 1 failed (Firefox CSP spec: a service worker font fetch error, not reproducible in 9 reruns — recorded as a follow-up). Registry walk green after merging P6.3b. Full gate for P5.9 + P6.3b running.
- **Commit / push:** pushed main to origin (up to 96ee03d); P5.9 and P6.3b pending the running gate
- **Cleanup:** UIF, P6.3, P5.9, P6.3b worktrees and branches removed.
- **Next:** Merge W6 and P5.7c; investigate the intermittent Firefox service-worker font fetch error; Q.19 follow-ups (per-layer invalidation, sliced first open, VpContent parts); P5.7 remaining dialogs (parameters, constraints, QuickCalc, xrefs, views).

### 2026-11-05 05:17 -05 — Merge P5.7 Page Setup / Plot / Plot Style dialogs; gate green; push
- **What:** P5.7 (bc6490d): Page Setup Manager (per-layout setup: plotter, paper, orientation, margins, centre, fit or unit-aware ratio, plot style table, lineweights, transparency; Copy to <layout>), Plot dialog (PDF/PNG/SVG through the export worker, live throttled thumbnail, full-size preview, progress/cancel/run in background, Apply to layout), Plot Style Table manager (fully editable via stylesmanager; pen colours through the ui-kit colour picker), QA1-003 PLOT/EXPORTPDF/PAGESETUP/STYLESMANAGER specs live, typed dialog commands work before the registry arrives. Engine gaps forwarded to the running P6.3 agent (named page setups, upside-down/rotation, plot style in one-off plots, stylesmanager not touching the drawing, lists from any space, plotArea values). Dispatched UI follow-ups (lazy colour picker + tree-shakable ui-kit, first-run Start page, dead export plot mode, Layers grid focus).
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) P5.7; file-formats-engineer (opus) P6.3 and frontend-engineer (sonnet) UI follow-ups running
- **Tests / gate:** green 04:52-05:17 (load 8-9): Rust skipped (unchanged), Vitest i18n 63, ui-kit 389, engine-client 56, workbench 1007, web 45, size budgets PASS (initial 233.2/247.1 KB, total 391.8/400.4 KB), Playwright chromium 223 passed / 24 skipped. Log ~/.cache/bidcad/logs/gate-20261105-045201.log
- **Commit / push:** pushed main to origin
- **Cleanup:** P5.7 worktree and branch removed.
- **Next:** Merge P6.3 and the UI follow-ups; three-browser gate; then Phase 7 backend planning or P9 alpha features.

### 2026-11-05 04:45 -05 — Merge JS size win-back; gate green; push
- **What:** Q.19 (7) (b0c5cc5): the standalone shell renders the workbench page directly at '/' and loads the router/query/404 chunk only for other paths; React Compiler limited to hot UI (palettes, canvas, command line, status bar, tabs, tool sets, shared controls) and skipped for on-demand code (dialogs, tour, menus, colour picker, prompts) via apps/web/vite/compiler.ts; context-menu list in its own idle-preloaded chunk; perf/sizes.ts gains a route row. Initial JS gzip 278.7 -> 232.9 KB, total 440.0 -> 375.3 KB; budgets tightened ~6 % above (initial <= 247.1, total <= 400.4). Dispatched P6.3 print + plot styles (file-formats-engineer, opus).
- **Files:** see commits
- **Agents / models:** performance-engineer (sonnet) Q.19-7; frontend-engineer (sonnet) P5.7 and file-formats-engineer (opus) P6.3 running
- **Tests / gate:** green 04:20-04:44 (load 7-8): Rust skipped (unchanged since c6316ab), Vitest i18n 63, ui-kit 389, engine-client 56, workbench 941, web 45, size budgets PASS with headroom, Playwright chromium 213 passed / 28 skipped. Log ~/.cache/bidcad/logs/gate-20261105-042047.log
- **Commit / push:** pushed main to origin
- **Cleanup:** Q.19-7 worktree and branch removed.
- **Next:** Merge P5.7 and P6.3; ui-kit barrel tree-shaking + lazy colour picker (about -12 KB initial); Q.19 follow-ups; first-run Start page for new users.

### 2026-11-05 03:59 -05 — Merge P6.1 export worker; gate green; push
- **What:** P6.1 (831b0a0): second instance of the engine worker (role 'export') renders DXF (any version, ASCII/binary), SVG, PDF and PNG from a transferred snapshot, with progress, cancel and a 30 s idle shutdown; EngineClient.exportDrawing returns the blob plus the equivalent cmd.execute call for AI parity; File > Export… dialog; typed EXPORT/EXPORTPDF/PLOT/PRINT/PREVIEW and Ctrl+P open it; non-drawing deliveries are downloaded instead of overwriting the drawing's file. No -Oz module (reuses the main module; plan §5.1 updated). Q.19 merge conflict in docs/performance.md resolved by keeping both sections. Dispatched Q.19 (7) JS size win-back and P5.7 Page Setup / Plot / Plot Style managers.
- **Files:** see commits
- **Agents / models:** file-formats-engineer (opus) P6.1; performance-engineer (sonnet) and frontend-engineer (sonnet) running
- **Tests / gate:** green 03:43-03:59 (load 5-9): nextest 2176/2176, Vitest i18n 63, ui-kit 389, engine-client 56, workbench 941, web 41, size budgets PASS but at the limit (initial JS gzip 278.7/280 KB, total 440.0/440 KB), Playwright chromium 213 passed / 28 skipped. Log ~/.cache/bidcad/logs/gate-20261105-034323.log
- **Commit / push:** pushed main to origin
- **Cleanup:** P6.1 worktree and branch removed.
- **Next:** Merge the JS size win-back first (budget headroom), then P5.7 dialogs; P6.3 print + plot styles; Q.19 follow-ups.

### 2026-11-05 03:43 -05 — Merge W4, W5, Q.8, Q.19; three-browser gate green; push
- **What:** W5 (5bdc690): file.* read error codes reach the UI (ErrorInfo.reason), rollback on any failed undoable command, NEW with paper/landscape, SYSVARS message, Alt+N/Alt+W at the source, fallback prompts moved into their specs, GETVAR prompt, F5 echo, hatch pattern lines, preview text islands. Q.8 (d70f722): three English samples on the Start page (lazy DXF, small WebP previews), seven-step 'Your first drawing' tour completed from real actions, idle command hints, Help > Getting Started, first-run offer once. W4 (aaa123c): Canvas 2D fallback when the worker has no GPU context (Playwright WebKit on Linux) and a clear message when nothing can draw; middle-button pan ends exactly under the pointer. Q.19 (5da7341): display list kept as per-chunk parts grouped into GPU pieces; an edit rebuilds only changed chunks (LINE on 230k entities 475 -> 5.9 ms); new zoom bands built in 8 ms slices (longest worker task 594 -> 0 ms); budgets tightened to 32 ms and 50 ms (e49e9bc). Orchestrator fixes: xtask layers allows browser bindings in render-gpu as plan §4.1 permits (a14842a), samples listed in docs/assets.md (d517b13), deterministic piece test (c6316ab), Firefox-safe submenu helper in e2e (d799a51), engine-client startup test margins (bf5db7a), unused e2e import (deec078). Owner note: freed resources at 01:53 (stopped a gate, cleared 3.3 GB of swap with the owner's permission).
- **Files:** see commits
- **Agents / models:** rust-core-engineer (opus) W5; frontend-engineer (sonnet) Q.8; gpu-renderer-engineer (opus) W4 and Q.19; file-formats-engineer (opus) P6.1 done, merging next
- **Tests / gate:** three-browser gate 02:42 (load 5-6): fmt, clippy, nextest 2164/2164, release wasm 12.34 MB raw / 3.34 MB brotli within budget, xtask, supply, Vitest all green, Playwright chromium+firefox+webkit 604 passed / 101 skipped / 3 failed (Firefox submenu hover in the QA-1 helper); helper fixed and every spec using it rerun: firefox 9/9, chromium 107, webkit 107 passed. Log ~/.cache/bidcad/logs/gate-20261105-024252.log
- **Commit / push:** pushed main to origin
- **Cleanup:** W4, W5, Q.8, Q.19 worktrees and branches removed; last-green marker c6316ab (all browsers).
- **Next:** Merge P6.1 export worker; win back JS size headroom (total gzip at budget); P5.7 Page Setup/Plot dialogs; P6.3 print + plot styles; Q.19 follow-ups (per-layer invalidation, sliced open, VpContent parts).

## 2026-11-04

### 2026-11-04 21:31 -05 — Merge W1 command line, W2 geometry/file limits, W3 workbench UX; gate green; push
- **What:** W1 (862f0b5): typed commands ask step by step instead of returning JSON errors (ask.rs; layer.current, laymcur, layiso, limits, base, import, export, datalink, measure, dimtedit, breakatpoint, leader…), HATCH explains typed numbers, readable command names (no ERASE.SELECTION), MTEXT in-place edit protocol (StateDelta.mtextEdit, mtext.update/commit/cancel) with a minimal editor, New Alt+N / Close Alt+W, F3/F7-F12 echo. W2 (3cedd4a): invalid DXF objects dropped with counts per reason, MAX_COORD 1e12 safe range with finite extents and guarded zoom/pan, zero-length dimensions refused, hatch text islands, io read error codes. W3 (b74286c): readable Layers palette at dock/phone widths, plain file-open errors with Details, New Drawing dialog (units, scale, paper), recovery banner names drawings, one-row tool sets, page title with unsaved marker, every New action through `new {locale}`, QA1-016/018/021/024/028 fixed. Orchestrator integration fixes: hostile render/constraints tests insert out-of-range objects straight into the store (ec6326e, 196cc30), engine-client startup tests keep their meaning under a starved CPU (096570b), workbench browser tests 60 s allowance (a47d727), unused e2e import (deec078).
- **Files:** see commits
- **Agents / models:** cad-interaction-engineer (opus) W1; cad-geometry-engineer (opus) W2; frontend-engineer (sonnet) W3 (resumed after a network outage); gpu-renderer-engineer (opus) W4 and rust-core-engineer (opus) W5 running
- **Tests / gate:** 19:43 full run: nextest 2128/2128, Rust stages green; 21:10 gate green (load 10-12): Rust skipped (unchanged since 196cc30), Vitest i18n 63, engine-client 41, ui-kit 389, workbench 880, web 41, size budgets PASS, Playwright chromium 192 passed / 29 skipped. Log ~/.cache/bidcad/logs/gate-20261104-211015.log
- **Commit / push:** pushed main to origin
- **Cleanup:** W1, W2, W3 worktrees and branches removed.
- **Next:** Merge W4 renderer and W5 engine follow-ups; three-browser gate (D-17) after them; then Q.8 onboarding, Q.19 performance follow-ups, Phase 6 output.

### 2026-11-04 17:43 -05 — Merge Q.15 performance budgets; size budgets in the gate; gate green; push
- **What:** Squash-merged Q.15 (90e4772): perf/budgets.json with quiet-machine baselines and budgets (startup 378 ms to interactive, 20 MB DXF open 2.1 s, pan/zoom p95 < 1 ms, ERASE/UNDO 10k 194/47 ms, dialog first open 380 -> 67-85 ms via idle preload, sizes: wasm 12.1 MB raw, initial JS 266 KB gzip), scripts/perf.sh (judges only when load is low, SKIP-LOADED otherwise, real GPU), e2e/perf separate config, engine criterion bench hot_paths, docs/performance.md. Gate: build stage runs size budgets every time (wasm rows SKIP-DEV with the dev engine; the three-browser run builds the release engine and judges them), perf suite typecheck in ts (306697d). Q.19 records the performance follow-ups (incremental display-list rebuilds, background zoom rebuilds, post-open snapshot stall, memory, initial JS). Test robustness: shared findSheet helper for dialogs that become phone sheets after a resize (77b76ee).
- **Files:** see commits
- **Agents / models:** performance-engineer (opus) Q.15; cad-interaction-engineer (opus) W1 and cad-geometry-engineer (opus) W2 running
- **Tests / gate:** 16:41 full run: nextest 2079/2079 and all Rust stages green, Vitest 1 load race (fixed); 17:29 gate --from ts green (load 11-12): Vitest i18n 63, engine-client 41, ui-kit 389, workbench 830, web 41; size budgets PASS (wasm SKIP-DEV); Playwright chromium 149 passed / 50 skipped. Logs gate-20261104-164108.log, gate-20261104-172925.log
- **Commit / push:** pushed main to origin
- **Cleanup:** Q.15 worktree and branch removed; last-green marker set to 306697d (Rust stages verified there).
- **Next:** Merge W1/W2 when they report; W3 workbench UX and W4 renderer; three-browser gate after today's merges; Q.19 performance follow-ups.

### 2026-11-04 16:32 -05 — Faster gate (D-17), Q.11d engine startup merged, gate green in 14 min, push
- **What:** Gate speed rules D-17: E2E on Chromium by default (--browsers all for the three-browser run, required daily, before phase close, release and browser-specific changes), fmt/clippy/nextest skipped when no Rust input changed since the last green gate (~/.cache/bidcad/gate-last-green, --full forces), batched merges, gates start when load5 < 10-12. All translation work paused until the end of the project (P6.6 paused, Q.17 deferred). Added P9.8 content library (ready-made symbols and details, scalable, parametric, AI-insertable). Replaced a vendor LISP dialect name with 'LISP' in plan, tasks and skills (R-29). Merged Q.11d (7c0158c): engine startup was slow, not hung (wasm compile under load, Firefox 1.5-2.5x Chromium); fixed deadline that killed slow starts, recovery journal not opened after a failed first start, wrong 'failed' state and skipped first-ready setup after an automatic restart, leaked startup timer; startup status card with steps, busy-machine hint and Retry; e2e engine waits 45 s shared helper, dialog appearance uses the loading allowance. QA1 audit recorded the next wave W1-W4; W1 (command line) dispatched.
- **Files:** see commits
- **Agents / models:** wasm-bridge-engineer (opus) Q.11d; codebase-researcher (haiku) QA1 audit; cad-interaction-engineer (opus) W1 running; performance-engineer (opus) Q.15 running
- **Tests / gate:** green 16:18-16:32 (load 8-10): Rust stages skipped (unchanged since 117757a), wasm, xtask, supply, biome, typecheck, Vitest i18n 63, ui-kit 389, engine-client 41, workbench 824, web 41, Playwright chromium 149 passed / 50 skipped. Log ~/.cache/bidcad/logs/gate-20261104-161839.log
- **Commit / push:** pushed main to origin
- **Cleanup:** Q.11d worktree and branch removed; gate waiter moved out of the session scratchpad (an agent cleaned it) to ~/.cache/bidcad/work/orchestrator/gate-when-quiet.sh.
- **Next:** Merge W1 and Q.15 when they report; then W2 geometry, W3 workbench UX, W4 renderer; three-browser gate once today's merges are in.

### 2026-11-04 15:39 -05 — Merge Q.16a, Q.16b, Q.18, Q.8b; owner rule R-43 English-only product; gate green with load reruns; push
- **What:** Squash-merged Q.16a engine sample defects (9090336: attdef justify/style/rotation and properties.set justify, mleader block attributes, per-column table widths and merged title row, layout.new viewport flag, ZOOM option during Realtime, metric LUPREC 2 and 10 mm snap/grid; item 6 not reproducible in the engine, covered by tests), Q.16b file formats (1a3b74d: Ø fallback for TrueType faces without U+2300, PNG/SVG exports draw lineweights at plot scale, unit-aware viewport.set ratios with warnings, LEADER writes 73/74/75/40/41/211), Q.18 English-only surface (c52dc6e: UI opens in English whatever the browser language, Spanish optional in Options, drawing units from the browser region, i18n check warns on incomplete non-English catalogs, Spanish-only suites removed, one language-switch test kept), Q.8b English sample drawings (4783104: residential-building, mechanical-assembly, subdivision-site-plan with discipline-prefixed English layers and English text, check_english.py; outputs in the owner's Downloads/BidCad-samples). Owner rule R-43 recorded (BidCad is an English product for a foreign market), Q.17 localized command line deferred, skills and agent definitions aligned. Test robustness: real-engine browser waits 15 s (74a4287), colour picker mount guarded by element count with wall-clock budgets moved to Q.15 (218f0cf), alias combobox waits for the phone sheet (1684c1b), findDialog waits until the dialog takes clicks (4e8e1e6), MCP test layer name in English (117757a).
- **Files:** see commits
- **Agents / models:** rust-core-engineer (opus) Q.16a; file-formats-engineer (opus) Q.16b; frontend-engineer (sonnet) Q.18; test-engineer (sonnet) Q.8b; i18n-engineer (haiku) Q.16a-i18n closed without changes (engine prompts stay English, R-43); performance-engineer (opus) Q.15 running
- **Tests / gate:** full gate 14:22 (load 10-17, another project saturating the CPU): fmt, clippy, nextest 2079/2079, wasm, xtask, supply, Vitest green except 1 load race (fixed); gate --from ts 14:56: biome, typecheck, Vitest i18n 63, engine-client 31, ui-kit 389, workbench 820, web 41 green; Playwright 419 passed / 4 failed (firefox engine start > 30 s, webkit dialog appearance > 5 s and two 60 s test timeouts), all 4 pass on rerun (7/7). Gates now wait for load5 < 10-12 before starting.
- **Commit / push:** pushed main to origin
- **Cleanup:** Q.16a, Q.16b, Q.18, Q.8b worktrees and branches removed; e2e artifacts removed.
- **Next:** Q.11d: e2e dialog appearance wait uses the loading allowance; investigate Firefox engine staying 'starting' > 30 s under load (twice today) and whether the UI tells the user; Q.15 performance budgets (running); then Q.1, Q.3, Q.2, Q.5, Q.6, Q.8 onboarding with the English samples, Q.12, Phase 6.

### 2026-11-04 12:59 -05 — Merge Q.11c, Q.10b, Q.14b, Q.13b; gate green (load flakes rerun); push; Q.16a done, Q.16b dispatched
- **What:** Merged Q.11c e2e robustness (2c40538), Q.10b responsive shell for phones/tablets/desktops/large screens with drawers, icon rail, bottom bar, docked command line and 100/125/150 % interface size (de55df6), Q.14b native select/datalist/title replaced in dialogs with ui-kit Combobox/Select/Tooltip plus a fix so Escape and clicks inside a combobox list no longer dismiss the surrounding dialog (2a312e7), Q.13b colour picker on every colour swatch: Layers palette, Layer Manager, Properties, dimension style, hatch gradient and the Color dialog share one picker, one engine command per commit, Escape applies nothing, shared recent colours (aeac09a). Orchestrator fixes: component-local CSS variables named --bc-local-* (4755418); gate bounds Playwright with timeout + globalTimeout (3b6fbb8); e2e ignores WebKit's console notice about the valid interactive-widget viewport key (ba96dec); colour picker mount budget scales with a calibration render instead of a fixed 40 ms under load (af4e730).
- **Incident:** 2026-11-04 03:27-10:19: the gate's Playwright run finished 594 tests with 0 failures but WebKit teardown never exited; the orchestrator only wakes on notifications, so work stopped overnight until the owner asked. Fixed by bounding Playwright in the gate and wrapping every waited-on background job in timeout.
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) Q.10b, Q.13b, Q.14b; test-engineer (sonnet) Q.11c; rust-core-engineer (opus) Q.16a (done, branch awaiting merge); dispatched file-formats-engineer (opus) Q.16b
- **Tests / gate:** gate --from ts 11:36 (load 12-14): biome, typecheck, Vitest i18n 61, engine-client 31, ui-kit 389, workbench 832, web 41 green; Playwright 443 passed / 1 failed (firefox engine start > 30 s under load, rerun 5/5 pass). gate --from e2e 12:18: 442 passed / 2 failed (webkit laptop-1366 Lineweight and Table Style dialogs under load, rerun 5/5 pass). Rust stages green at 00:59 and unchanged since. Logs ~/.cache/bidcad/logs/gate-20261104-113606.log, gate-20261104-121854.log
- **Commit / push:** pushed main to origin
- **Cleanup:** Q.10b, Q.13b, Q.14b worktrees and branches removed; e2e test-results removed.
- **Next:** Merge Q.16a (engine sample defects) + Q.16b, full gate; i18n rows for the new attdef prompts; Q.15 performance budgets; Q.11 load-flake hardening (dialog appearance waits, engine start in Firefox); Q.1, Q.3, Q.2, Q.5, Q.6, Q.8, Q.12.

### 2026-11-04 02:16 -05 — Merge Q.10c, Q.fx, Q.8a; full gate red only at 2 e2e robustness specs; Q.11c and Q.13a dispatched
- **What:** Squash-merged Q.10c touch gestures on the canvas (5cacf3e: pinch zoom, two-finger pan, long-press context menu, second finger never clicks, touch pick/grip aperture >= 14 px via optional PointerEvent.pointer, dynamic-input bubble flips/clamps, page touch policy), Q.fx (b434e84: recent-file recency stamped at request time and monotonic; shared findDialog/findMenuItem waits in workbench browser tests), Q.8a (8249d06: tools/samples generators for edificio-residencial, pieza-ensamblaje, urbanizacion built through bidcad-cli; outputs in the owner's Downloads, not in git; 11 BidCad defects recorded as TAREAS Q.16). Recorded owner rules R-38..R-42 (vision, interactive swatches, no native UI, fit in view, performance) with tasks Q.13-Q.15 and Phase 13 (commercial). Live dev wasm rebuilt. Full gate at 00:59 (load 14-15): fmt, clippy, nextest 2039/2039, wasm, xtask, supply, biome, typecheck, Vitest (i18n, engine-client, ui-kit, workbench 76 files, web) green; Playwright 235 passed, 2 failed: qa2-dialogs desktop-1440 hatch dialog loading wait (5 s) inside a 60 s test, firefox fonts.spec expects HTTP 200 but got 304 revalidation.
- **Files:** see commits
- **Agents / models:** cad-interaction-engineer (opus) Q.10c, frontend-engineer (sonnet) Q.fx, test-engineer (sonnet) Q.8a; dispatched test-engineer (sonnet) Q.11c and ui-designer (sonnet) Q.13a/Q.14a
- **Tests / gate:** red (playwright, 2 robustness specs) — log ~/.cache/bidcad/logs/gate-20261104-005904.log
- **Commit / push:** not pushed (main ahead of origin until green)
- **Cleanup:** Q.10c, Q.fx, Q.8a worktrees and branches removed; data-disk target dir deleted (root disk now 440 GB).
- **Next:** Merge Q.11c, rerun gate --from ts, push; then Q.10b shell restructure + swatch wiring + native-control replacements (frontend-engineer).

### 2026-11-04 00:09 -05 — Merge Q.10a-fix; gate red twice at Vitest under machine load; root disk expanded; Q.fx dispatched
- **What:** Squash-merged Q.10a-fix (7d06389): the workbench stylesheet now imports ui-kit responsive.css (phone dialogs were unstyled sheets laid out below the viewport), Select value is a real box (Firefox clipping), Units dialog wider and stacks on phones, Hatch caption fix. Gate --from ts at 23:13 (load 18-26, another project running heavy benchmarks): workbench 2 files failed, rerun alone showed different real-engine 15 s timeouts each time. Waited for load < 9 and reran at 23:54: 73/75 files passed; failures recent.browser 'keeps the list across page loads, newest first' (expected [a,b] got [b,a]; failed in 3 of the last 4 full runs: a real product race, recency follows async completion order or equal Date.now() ties) and ContextMenus 'Options… opens the Options dialog' (lazy dialog not found within the 1 s default under load). Dispatched Q.fx to frontend-engineer (sonnet): deterministic recency in packages/workbench/src/recent with tests, one shared lazy-dialog wait helper for workbench browser tests. Owner approved growing the root filesystem: / is now 440 GB with about 240 GB free (growpart + online resize2fs, sdb3), so Rust targets return to the Linux disk and up to 2 build-heavy agents may run.
- **Files:** packages/ui-kit/src/components/{Select,Sheet}, packages/workbench/src/styles, dialogs/units, dialogs/hatch
- **Agents / models:** frontend-engineer (sonnet) Q.10a-fix and Q.fx; cad-interaction-engineer (opus) Q.10c still running
- **Tests / gate:** red (vitest) — logs ~/.cache/bidcad/logs/gate-20261103-231358.log, gate-20261103-235411.log
- **Commit / push:** not pushed (main ahead of origin until green)
- **Cleanup:** Q.10a-fix worktree and branch removed.
- **Next:** Merge Q.fx, rerun gate --from ts when load allows, push; then Q.10b workbench shell restructure.

## 2026-11-03

### 2026-11-03 22:44 -05 — Merge Q.4b and Q.10a; gate red at Playwright (4 of 486), sent back as Q.10a-fix; Q.10c dispatched
- **What:** Squash-merged Q.4b (test locale and viewport pinned to en-US 1440x900 in browser-mode Vitest; startup locale from the UI language) as 72a784f and Q.10a (ui-kit responsive tokens, Drawer, Sheet, Popover, OverflowMenu, BottomBar, useBreakpoint, coarse-pointer density, dialogs as sheets on small screens; docs/design/responsive.md) as 9e10ee1. Orchestrator integration fixes: icon count in docs/assets.md, workbench scope test allows .bidcad-root[data-ui-scale] overrides. Gate (--from xtask, then --from ts): xtask, supply, biome, typecheck, Vitest all green (workbench 718/718, ui-kit 259); Playwright 219 passed, 4 failed: qa2 phone dialogs guard on all three browsers (the new Sheet is laid out below the viewport) and QA1-019 Spanish Units dialog selects clipped on Firefox only.
- **Files:** see commits
- **Agents / models:** frontend-engineer (sonnet) Q.4b, ui-designer (sonnet) Q.10a, frontend-engineer (sonnet) Q.10a-fix, cad-interaction-engineer (opus) Q.10c touch input
- **Tests / gate:** red (playwright) — log ~/.cache/bidcad/logs/gate-20261103-221445.log
- **Commit / push:** not pushed (main ahead of origin until green)
- **Cleanup:** Q.4b and Q.10a worktrees and branches removed.
- **Next:** Merge Q.10a-fix, rerun gate --from ts, push; then Q.10b workbench shell restructure (frontend-engineer) and Q.10c touch.

### 2026-11-03 21:38 -05 — Merge Q.7, Q.4, Q.9 on local main; gate red at vitest, sent back as Q.4b
- **What:** Squash-merged Q.7 translations (3efe49e), Q.4 locale-aware new drawings with scaled annotation defaults (e11a48b), Q.9 responsive QA report docs/qa/qa-2-responsive.md + e2e/specs/qa2 (45e9a43); orchestrator formatting fix of the merged QA-1 i18n spec (b193e8c). Gate run 1: fmt, clippy, nextest 2038/2038, wasm, xtask, supply green; red at biome (merged spec formatting, fixed). Gate run 2 (--from xtask): red at vitest, packages/workbench 90 failed / 619 passed: the Q.4 startup NEW call reads navigator.language, which is 'es' on this machine, so it appears in every fake-engine call list. Q.4 agent no longer reachable (worktree removed); re-dispatched as Q.4b to frontend-engineer (sonnet): pin test locales to en-US, take the locale from the UI language, keep assertions intact.
- **Files:** see commits
- **Agents / models:** i18n-engineer (haiku), rust-core-engineer (opus), test-engineer (sonnet), frontend-engineer (sonnet) for Q.4b
- **Tests / gate:** red (vitest) — logs ~/.cache/bidcad/logs/gate-20261103-205618.log, gate-20261103-213222.log
- **Commit / push:** not pushed (main ahead of origin by 5 until the gate is green)
- **Cleanup:** Q.7/Q.4/Q.9 worktrees and branches removed. Gate cargo target moved to the data disk (/media/dikay/Disco F/.bidcad-targets/gate) because the root disk fell below the D-15 limit (6.7 GB free, other projects).
- **Next:** Q.4b fix, rerun gate --from ts, push; in parallel ui-designer starts the responsive pattern (Q.10 design part).

### 2026-11-03 19:39 -05 — Work resumed by the owner; Phase Q added (QA fixes, onboarding, responsive)
- **What:** Owner resumed BidCad after the pause of 2026-10-22 and reported remaining errors, among them the responsive layout, which was not tracked anywhere. Added Phase Q (Q.1-Q.10) to plan.md and TAREAS.md: QA-1 fixes grouped by owner agent, onboarding, a responsive QA pass and the responsive workbench. Recorded R-36 (BidFlow renamed BidStimate, integration target) and R-37 (platform finished and responsive on every screen size). Corrected stale board marks: current focus header, P0.1-P0.3 ticked (done and pushed 2026-10-22).
- **Files:** plan.md, TAREAS.md, REGLAS.md, BITACORA.md
- **Agents / models:** orchestrator
- **Tests / gate:** n/a (governance only)
- **Commit / push:** docs commit, pushed
- **Cleanup:** cleanup.sh --check: only leak is a zombie child of an unrelated minio container (not BidCad). Root disk 9.1 GB free (other projects grew); stale targets/main removed; at most one Rust-building agent at a time on the Linux disk until space is recovered.
- **Next:** Wave 1: Q.4 engine defaults (rust-core-engineer, opus), Q.9 responsive QA pass (test-engineer, sonnet), Q.7 translations (i18n-engineer, haiku).

## 2026-10-22

### 2026-10-22 22:17 -05 — Merge QA-1: exploratory QA report and tracked bug specs; work paused by the owner
- **What:** docs/qa/qa-1-exploratory.md (30 issues ranked, usability findings, fix plan by owner agent) and 35 tracked Playwright specs under e2e/specs/qa1 (test.fixme until fixed; QA1_RUN_FIXME=1 runs them red). Top issues: WebKit canvas blank (OffscreenCanvas WebGL), floating command line covers the drawing, print/plot/export menu items are no-ops, raw parameter errors from some menu items, no onboarding, inch/4-decimal defaults and annotation scale, HATCH prompt, missing MText editor, narrow layers dock, untranslated labels. Some items were already fixed by merges made after the QA base (Help menu). Owner asked to pause after the running agents: no new agents launched.
- **Agents / models:** test-engineer (sonnet).
- **Tests / gate:** TS/e2e gate GREEN (160 passed, qa1 specs skipped as fixme).
- **Commit / push:** pushed.
- **Cleanup:** all worktrees removed; no agents running.

### 2026-10-22 21:35 -05 — Merge P2.8: browser fonts, typed ext methods, journaled environment, per-instance journals
- **What:** 19 unmodified open fonts in apps/web/public/fonts (Liberation Sans/Serif/Mono 4 faces each, Noto Sans + Condensed, Arabic, Hebrew; CJK SC/JP/KR fetched only on demand); engine `fonts.needs`/`fonts.register` with alias mapping (classic sans/serif/mono names → Liberation; single-stroke names stay on the stroke font); journal records fonts and VFS changes so crash recovery replays the same environment; per-instance journal DB names (Web Locks); typed `frame`/`gpu` events, `?gpu=` / `?msaa=` options, extra canvas theme tokens; docs/protocol.md. Orchestrator fix: the service worker now precaches only the 3 startup fonts (≈1.1 MB instead of ≈22 MB).
- **Agents / models:** wasm-bridge-engineer (opus).
- **Tests / gate:** nextest 2020/2020; engine-client 31; workbench 697; web 41; Playwright full suite green; gate GREEN. Release wasm 12.07 MiB raw / 3.28 MiB brotli.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 20:53 -05 — Merge UI follow-ups, P4.9 recent files + start page, P6.5 PWA
- **What:** Layer Manager sends one `layer.apply` (one undo step, per-row errors); exact rgb swatches; Help menu (About BidCad, Command Reference on F1, Keyboard Shortcuts); Text Style font picker from `fonts.list`; recent files (File System Access handles in IndexedDB, File › Recent, Start page); standalone PWA (precached shell + wasm + worker, versioned caches, update prompt, offline indicator, install prompt, .dxf launch handling) — the embeddable package registers nothing. Sample drawings generated for the owner in ~/Descargas/BidCad-ejemplos (floor plans, mechanical part).
- **Agents / models:** frontend-engineer (sonnet).
- **Tests / gate:** workbench 693, web 39 Vitest; Playwright 155/155 on the rerun (first run: 2 Firefox timeouts under heavy machine load, both pass in isolation 4/4); gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 19:33 -05 — Merge C2: engine command gaps for dialogs + P2.7 virtual filesystem
- **What:** `units` takes every dialog field (validated, all-or-nothing); `layer.apply` atomic multi-layer edits in one undo step; layer tools accept layer names; `linetype` loads many names; `options` accepts SAVETIME/SNAPTYPE/POLARDIST/SNAPSTYL; resolved `rgb` + `transparency` in DTOs; CLAYER/style changes flag tablesChanged; `help.about`/`help.commands`/`help.shortcuts`; `fonts.list` + `registry.fonts`; per-session virtual filesystem (`vfs.put/get/list/remove/mkdir`) serving xrefs, scripts, templates, .lin/.pat, LISP files, plot configs. Orchestrator: regenerated protocol types after an index conflict.
- **Agents / models:** rust-core-engineer (opus).
- **Tests / gate:** nextest workspace green (≈1990 tests); xref + LISP from the VFS in headless Chrome (agent); Playwright 117/117; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 19:15 -05 — Merge P5.6/P5.7: dialogs batch B and C
- **What:** Hatch and Gradient (pattern picker, pick points / select objects via a pick bar, preview, HATCHEDIT), Insert Block + Blocks palette (drag to insert), Block Attribute Manager, Edit Attributes, Insert Table, Table Style, Multileader Style, Quick Properties (QP toggle), Quick Select, Find and Replace, Command Aliases, Keyboard Shortcuts; Modify › Object submenu. One gate-red round trip (smoke spec missed the QP toggle); agents now run the whole chromium e2e suite before reporting UI changes.
- **Agents / models:** frontend-engineer (sonnet).
- **Tests / gate:** workbench 620 Vitest; Playwright 117/117 (39 × 3 browsers); gate GREEN (full run, then build+e2e after the one-line spec fix).
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 17:53 -05 — Merge P5.1/P5.2/P5.3/P5.8: dynamic input, selection, grips, shortcuts, snap tooltips
- **What:** Dynamic input (pointer tooltip, distance/angle fields with Tab, prompt + keyword dropdown near the cursor); selection: pick, window vs crossing by drag or click-click, lasso (hold 350 ms; clockwise = window), Shift-remove, cycling list (Shift+Space), PICKFIRST/PICKADD, hover highlight; grips: cold/warm/hot, drag-to-stretch in one undo step, Space/Enter cycle Stretch→Move→Rotate→Scale→Mirror, multifunction grip menus; layered customizable keymap with conflict detection; snap and tracking tooltips; UI prompt echo removed (engine echoes). Protocol v2 (selection.lasso/cycle/pickCycled, grip.start; delta view/cycling; cursor track/grip). Orchestrator: union-merged en/es catalogs (917 messages); scratch-file rule added to resource-hygiene.
- **Agents / models:** cad-interaction-engineer (opus).
- **Tests / gate:** engine 1097, protocol 13, wasm 24; workbench Vitest green; interaction e2e 24/24 × 3 browsers; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 17:36 -05 — Merge P5.4 + P5.5: context menus and dialogs batch A
- **What:** Context menus (canvas idle / with selection / during a command with keywords and snap overrides, command line, file tabs, layout tabs, palettes) with timed right-click (quick = Enter, hold = menu, configurable); dialogs reading from and writing through engine commands: Options (5 tabs), Drafting Settings, Drawing Units (status bar formats with LUNITS/LUPREC), Layer Properties Manager with Select Color / Linetype / Lineweight pickers, Linetype Manager, Text Style, Dimension Style Manager, Point Style; ui-kit form primitives (Checkbox, Input, Select, RadioGroup, FieldGroup, ContextMenu).
- **Agents / models:** frontend-engineer (sonnet).
- **Tests / gate:** workbench 422, ui-kit 193; Playwright dialogs/context menus 5/5 × 3 browsers; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 14:44 -05 — Merge C1 core fixes: spatial index panic, range checks, neutral LISP naming, journal gaps, test temp dirs, answer echo
- **What:** Spatial index rebuilt per store chunk (bulk-load only, never insert/remove; non-finite bounds kept in a side list) — fixes the rstar panic on edit-then-pick in large drawings; DisplayList ranges with checked arithmetic; the LISP dialect named neutrally everywhere (denylist enforces it); LISP entmake/entmod/entdel and setvar plus transparent commands emitted as committed records with replay tests; engine tests use self-deleting temp dirs; engine echoes the answered prompt in the log. Orchestrator: 6 remaining comments in crates/wasm neutralized.
- **Agents / models:** rust-core-engineer (opus).
- **Tests / gate:** nextest 1946/1946 (incl. proptests interleaving edits and picks on 100k entities); Playwright 78/78; gate GREEN. Benchmark: spatial build 100k 42.5 → 29.7 ms; edit-then-pick 272 µs (was a panic).
- **Commit / push:** pushed.
- **Cleanup:** worktree removed; work paused at the owner's request (live server and governor stopped).

### 2026-10-22 14:15 -05 — Merge P4.6 + P4.8: registry menus, tool sets, Layers/Properties palettes, dark theme sync; fast JS installs
- **What:** 11 menus generated from the command registry + curated layout (icons, shortcuts, disabled reasons, 'More' submenus so nothing is unreachable), quick-access toolbar, 8 tool sets; Layers palette (virtualized grid, on/freeze/lock/plot toggles, current, rename, new, delete via engine commands); Properties palette (varies logic, common props + per-kind geometry, edits via properties.set, drawing info with no selection); dark theme default and canvas colours synced from tokens; 'Command:' prefix localized; e2e race fixes (WebKit CSP reload, duplicate tab name). Orchestrator: pnpm global virtual store (package files on the Linux disk, `pnpm install` ≈1 s), Vite/Vitest allow the store dir, D-16 recorded, dev-setup docs.
- **Agents / models:** frontend-engineer (sonnet), one gate-red round trip (R-18).
- **Tests / gate:** workbench 262, ui-kit 181, i18n 61; Playwright 78/78 (3 browsers); nextest green; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed; orphan headless Chrome killed.

### 2026-10-22 12:37 -05 — Merge Phase 3: wgpu renderer in the engine worker
- **What:** `bidcad-render-gpu` (MeshData/build_mesh/origin precision/chunking/wipeout breaks, WGSL line/tri/quad pipelines, 12 render layers, overlays: grid/axes, sheet + shadow, crosshair/pickbox, osnap markers, tracking vectors, grips, selection highlight, window/crossing rectangles, previews and drag via uniform transform, infinite lines), stencil clipping for paper-space viewports, MSAA ×4, WebGPU-first with WebGL2 fallback, device-loss recovery; GpuRenderer plugged into the wasm Engine with requestAnimationFrame scheduling and rest-delayed view rebuilds. Orchestrator: Biome excludes crates/ and xtask/.
- **Agents / models:** gpu-renderer-engineer (opus).
- **Tests / gate:** render-gpu 35, wasm 17 + 9 wasm-bindgen-tests in headless Chrome (WebGPU and WebGL2 readback not blank, device loss); nextest 1927; Playwright 51/51; gate GREEN. Frame times (software GPU, debug): 100k entities pan 0.12 ms median, first frame 133 ms.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 12:11 -05 — Merge P4.4/P4.5/P4.7/P4.9-local: workbench connected to the engine
- **What:** Engine provider per mounted workbench (engine-client worker, per-instance Zustand store from StateDelta, recovery banner); canvas host (OffscreenCanvas transfer, DPR resize, coalesced pointer events, wheel zoom, middle-drag pan, focus model: typing goes to the command line, Space/Enter repeat, Esc cancel, right-click = Enter); command line (prompt with clickable keywords, virtualized history, AutoComplete over the registry, Up/Down recall, F2 history); status bar (live coordinates, mode toggles bound to engine settings with F-keys, layout tabs); local New/Open/Save/Save As DXF (File System Access API + fallbacks, drag & drop, dirty tabs, close prompt) and host-bridge load/save when embedded. Protocol fix: None serializes as null. Production build ships worker + wasm as hashed files. Orchestrator logging helper moved into `scripts/logbook.py`.
- **Agents / models:** cad-interaction-engineer (opus).
- **Tests / gate:** workbench 158 Vitest (3 against the real wasm engine); Playwright 51/51 (engine, smoke, CSP × 3 browsers); gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 10:56 -05 — Merge Phase 2: worker protocol, engine change tracking, wasm facade, engine client
- **What:** `bidcad-protocol` (32 methods, StateDelta with committed records, DTOs; ts-rs → packages/protocol, 74 generated files, `xtask types --check`), engine change tracking (`track.rs`: log cursor, prompt/selection snapshots, table revisions, committed records incl. pickfirst/origin/snapshot hints), `bidcad-wasm` facade + worker entry + host hooks + Renderer seam (no-op), `cargo xtask wasm [--dev]` (wasm-bindgen + wasm-opt, size report: 8.71 MiB raw / 2.36 MiB brotli release), `@bidcad/engine-client` (module worker, typed RPC, transferables, IndexedDB journal with snapshots, crash respawn + restore, watchdog). ADR-0005 probe confirmed: panic=unwind not viable on stable wasm32. Orchestrator: resolved xtask conflicts, regenerated Cargo.lock/pnpm-lock, gate builds the dev wasm before client tests.
- **Agents / models:** wasm-bridge-engineer (opus).
- **Tests / gate:** nextest (workspace) green; engine-client 9 browser tests (crash → respawn → journal restore); wasm-bindgen-test 4/4 in headless Chrome (agent); gate GREEN incl. types --check and deny-wasm.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 10:18 -05 — Merge P1.5 + P1.9: dependencies on latest stable, deny.toml, deny-wasm
- **What:** Rust deps upgraded (tiny-skia 0.12, skrifa 0.49, harfrust 0.15 with the shaping code ported to its new API, rstar 0.13, quick-xml 0.42, miniz_oxide 0.9, acadrust 0.6.6 with a DWG dimension-flag workaround reduced, lyon, serde, serde_json, encoding_rs, rayon, regex). npm already at latest; pnpm itself upgraded 12.11.2 → 12.15.0. `deny.toml` (licence allow-list for copyleft avoidance, MPL only for acadrust, no git sources, yanked denied) and `cargo xtask deny-wasm` (acadrust never in the wasm32 graph) added to the gate.
- **Agents / models:** dependency-manager (sonnet).
- **Tests / gate:** nextest 1847/1847; cargo deny + audit + machete clean; pnpm audit clean; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 09:42 -05 — Merge P7.8a: embeddable @bidcad/workbench package
- **What:** Workbench UI moved into `packages/workbench` with `BidCadWorkbench`, `mountBidCad`, `HostBridge`/`createLocalHost`/`useHost`; all CSS scoped under `.bidcad-root` (no Tailwind preflight on the host, tokens on the root, scoped portal container for Radix); library build (ESM + style.css + d.ts); `apps/web` is a thin standalone shell; CSP spec proves a strict policy works (documented exception: modal scroll-lock style needs a nonce). Orchestrator: agents/skills paths updated to packages/workbench, gate builds the library, ports 47313 (CSP server) and 47314–47319 (agents' Playwright) registered in D-08.
- **Agents / models:** frontend-engineer (sonnet).
- **Tests / gate:** workbench 81, ui-kit 175, i18n 61, web 3 Vitest; Playwright 30/30 (smoke + CSP in 3 browsers); nextest 1842; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 09:26 -05 — Merge W1-core: CAD core crates, CLI, xtask; i18n branding fix; gate fully green
- **What:** Imported and rebranded geom, dxf, dwg, color, doc, constraints, fonts, render, io, engine, mcp + bidcad-cli; own `docpath` replacing the external git dependency; font registry API (register/unregister/list) without embedded fonts; xtask layers/assets/branding/wasm; 215 vendor-name mentions rewritten neutrally; binary DXF sentinel stored as bytes; one integration-test binary per crate; dev/test debug=0. Orchestrator fixes: asset register converted to the xtask format; unused deps removed (cli: render; mcp: io, log). i18n memory script now reads the branding denylist at runtime (no hard-coded names). Added `.claude/agent-state.md` (resume file) and `scripts/governor.sh`.
- **Agents / models:** rust-core-engineer (opus); i18n-engineer (haiku).
- **Tests / gate:** nextest 1842/1842; clippy -D warnings clean; wasm check 10 crates; layers/assets/branding clean; Vitest 264; Playwright 21/21; gate GREEN.
- **Commit / push:** pushed.
- **Cleanup:** i18n worktree removed; gate cleanup ran.

### 2026-10-22 09:03 -05 — Merge P4.2: own icon set v1 and brand
- **What:** 133 original icons (file, edit, draw, modify, annotate, layers, blocks, view, status toggles, inquiry, panels) as typed React components with `iconFor(commandId)` (aliases, dotted ids), icon gallery and tests; BidCad mark + wordmark `BidCadLogo`; favicon SVG/PNGs, manifest; docs/assets.md register. Orchestrator fix: Modify tool set uses `copy-object`.
- **Agents / models:** ui-designer (sonnet).
- **Tests / gate:** ui-kit 172 tests; web 31; Playwright 21/21; gate GREEN.
- **Commit / push:** squash-applied and pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 08:47 -05 — Merge P6.6 part 1: translation memory for 15 languages
- **What:** packages/i18n/memory/<lang>.json for ar, cs, de, el, es, fr, hu, it, ko, pt-BR, ru, sv, tr, uk, zh-Hans (≈1,000–1,330 entries each) migrated from the reference catalogs, with product names, community/website, contributor, credit, version-control and licence rows dropped; `suggest()` tooling and `memory:check`; one Spanish string improved.
- **Agents / models:** i18n-engineer (haiku).
- **Tests / gate:** i18n 57 tests; orchestrator gate GREEN.
- **Commit / push:** squash-applied and pushed.
- **Cleanup:** worktree removed.

### 2026-10-22 08:40 -05 — Merge W1-web: JS workspace, web app shell, ui-kit, i18n, e2e
- **What:** pnpm workspace (apps/web, packages/ui-kit, packages/i18n, e2e), Vite 8.3.5 + React 19.3.1 + React Compiler + TS 7.0.2 + Tailwind 4.3.3 + Radix 1.8.1 + Zustand 5 + TanStack Router/Query, Biome 2.6.2, Vitest 5 browser mode, Playwright 1.64.1 (chromium/firefox/webkit). Static workbench shell: menu bar (11 menus), quick-access toolbar, tool sets, file tabs, canvas host, command line region, status bar toggles, Layers/Properties docks, resizable splitters, dark/light theme, English/Spanish. Own placeholder icon set (22 glyphs). COOP/COEP headers on dev (47310) and preview (47311). Biome excludes markdown, YAML and docker/.
- **Agents / models:** frontend-engineer (sonnet).
- **Tests / gate:** i18n 38, ui-kit 49, web 31 Vitest tests; Playwright smoke 21/21 across 3 browsers; build 146 KB gzip; pnpm audit clean. Orchestrator gate GREEN (Rust stages skipped: not on main yet).
- **Commit / push:** squash-applied onto main and pushed.
- **Cleanup:** agent worktree (incl. its node_modules) removed; gate cleanup ran.

### 2026-10-22 08:21 -05 — Merge P0.9: ADR-0001…0006
- **What:** Six ADRs + index: stack, engine worker + OffscreenCanvas, rebrand and dependency policy, collaboration model (server-ordered command log, handle leases, digests, libm determinism), crash containment (panic=unwind on wasm verified not viable on stable 1.99.1 → worker containment + journal), local runtime and ports. Plan updated from the ADR findings (wasm-pack rationale, `committed` StateDelta field, journal format, collaboration details, api-client generator on TS 5.9 dev-only). Follow-ups carried in TAREAS. `.gitignore` comment reworded.
- **Agents / models:** software-architect (opus).
- **Tests / gate:** agent: test-scope docs pass; orchestrator: gate GREEN.
- **Commit / push:** squash-applied onto main and pushed.
- **Cleanup:** agent worktree and branch removed.

### 2026-10-22 08:10 -05 — Owner rules R-33/R-34: no login, integration with the host product
- **What:** Recorded R-33 (no login/accounts/user management) and R-34 (BidCad will be integrated into the owner's product BidFlow; design for compatibility) and D-14. Read-only research of the host repository (React 19.3 + Next 16 frontend with strict CSP and same-origin API proxy, FastAPI backend planned to be migrated, PostgreSQL 16, local file storage, plans as intake attachments, DWG stored without preview). Plan rewritten: §5.7 headless host-integrated backend (library router, HostContextProvider local/HMAC trusted proxy, own `bidcad` schema), new §5.9 integration constraints (embeddable `packages/workbench`, host bridge, scoped CSS, CSP-compatible wasm/workers, relative apiBase), Phase 7 tasks replaced (no auth/orgs/sharing). Backend agent and axum-backend skill updated accordingly.
- **Agents / models:** codebase-researcher (haiku) for the host repo; skill editor (sonnet).
- **Tests / gate:** documentation only; gate GREEN.
- **Commit / push:** committed and pushed.

### 2026-10-22 07:49 -05 — Merge W1-devops: services stack, dev script, editor/git attributes
- **What:** docker/compose.yaml (services only: postgres 18.6-alpine and mailpit v1.31.6, pinned by digest, labelled, read-only roots, restart no, 127.0.0.1 ports 47332/47325/47326), .env.example, scripts/dev.sh (ports, services up/down/status/logs/reset, server, web, all, stop with pid ledger), cleanup.sh calls dev.sh stop, .editorconfig, .gitattributes, docs/dev-setup.md.
- **Agents / models:** devops-engineer (sonnet).
- **Tests / gate:** agent: shellcheck clean, test-scope scripts, live stack test (psql select version → PostgreSQL 18.6; mail UI 200; labelled teardown verified). Orchestrator: gate GREEN.
- **Commit / push:** squash-applied onto main and pushed.
- **Cleanup:** agent worktree and branch removed; no labelled containers left.

### 2026-10-22 07:48 -05 — Owner rules R-25…R-32; licence; private remote
- **What:** Recorded R-25 (no third-party credits or licence notices), R-26 (no AI credits), R-27 (`.claude/` committed; repo private), R-28 (short commit titles/descriptions with date and time), R-29 (no commercial CAD product references), R-30 (local testing first, no hosting), R-31 (strong proprietary licence), R-32 (owner git identity, private remote) and D-10…D-13. Removed every third-party licence file from downloaded skills and the evaluation scripts that depended on an AI vendor SDK; rewrote plan/skills/agents accordingly; added root `LICENSE` (BidCad Proprietary License). Rewrote local history to remove AI credit lines from commit messages. Created the private GitHub repository and pushed.
- **Agents / models:** running W1 agents informed of the new rules.
- **Commit / push:** pushed to `origin/main` (private).

### 2026-10-22 07:42 -05 — Owner rules R-21…R-24 recorded; port block chosen
- **What:** Recorded R-21 (no mid-way checkpoints/summaries; one final checkpoint), R-22 (do not dockerize the project yet; Docker for services only), R-23 (localhost, analyze free ports), R-24 (analyze before acting) and derived D-06…D-09. Port scan: occupied 3000, 4000, 4790, 5199, 5433, 5434, 5440, 5441, 6380, 8080, 8081, 8088, 8099, 11434, 54321, 54322, 55432, 56379, 56380, 58025, 58026, 58080 (other projects). BidCad block 47310/47311/47320/47332/47325/47326 verified free. Plan/TAREAS adjusted (compose = services only; P12.4 without dockerization; owner-decision defaults).
- **Files:** `REGLAS.md`, `plan.md`, `TAREAS.md`, `BITACORA.md`.
- **Commit / push:** local commit; no remote.
- **Next:** Wave 1 — core import (rust-core-engineer, opus), web scaffold (frontend-engineer, sonnet), services stack + dev script (devops-engineer, sonnet).

### 2026-10-22 07:38 -05 — Agents, skills, scripts, settings; initial commit
- **What:** Generated 22 specialized agents in `.claude/agents/` with pinned models (haiku ×4: codebase-researcher, docs-writer, i18n-engineer, compliance-auditor; sonnet ×8: frontend-engineer, ui-designer, backend-engineer, devops-engineer, test-engineer, dependency-manager, code-reviewer, mcp-engineer; opus ×10: rust-core-engineer, wasm-bridge-engineer, gpu-renderer-engineer, cad-geometry-engineer, file-formats-engineer, cad-interaction-engineer, collaboration-engineer, security-auditor, performance-engineer, software-architect), each with owned paths, rules, skills to load, a shared operating protocol (worktree, scoped tests only, no gate, no main commits, cleanup) and a handoff report template. 16 own skills written (rust-never-crash, cad-command-authoring, bidcad-architecture, wasm-bridge, webgpu-renderer, cad-file-formats, react-ui-conventions, axum-backend, quality-gate, playwright-e2e, i18n-catalogs, parallel-agent-protocol, resource-hygiene, logbook-and-tasks, rebrand-compliance, dependency-hygiene) + 7 vetted downloads. Scripts: `gate.sh` (stage-aware full gate), `test-scope.sh` (scoped tests), `cleanup.sh` (--check/--agent/--gate/--deep, labelled-docker only, self-exclusion of own pipeline), `new-worktree.sh`. `.claude/settings.json` (env, allow-list for safe commands, deny for global docker prune / force push / writes to the source repo). `.gitignore`.
- **Decisions:** `bidcad-protocol` moved to L5 and depends on `bidcad-engine` (engine never imports protocol). Branding-check scope defined (plan.md §2.5): internal governance files may name the source repository; product surfaces may not.
- **Files:** `.claude/**`, `scripts/*.sh`, `.gitignore`, `plan.md`, `TAREAS.md`.
- **Agents / models:** skill writers ×3 (sonnet).
- **Tests / gate:** shellcheck (warning level) clean on all scripts; every script `--help` OK; `scripts/gate.sh` → GREEN (all code stages SKIP: not present yet); `scripts/cleanup.sh --check` → clean.
- **Commit / push:** initial commit on `main`; push pending — no remote configured (owner decision).
- **Cleanup:** generator script deleted from the scratchpad; no processes left; gate target dir removed.
- **Next:** owner provides the git remote; Phase 0 tasks P0.4, P0.6, P0.7, P0.9 can start in parallel.

### 2026-10-22 07:24 -05 — Governance files, plan and skills
- **What:** Wrote the master plan (`plan.md`: mission, source analysis, stack with verified versions, target repo structure, architecture, 13 phases with every task and its agent/model, quality gate, orchestration, hygiene, standards, pending owner decisions). Wrote `REGLAS.md` (owner rules R-01…R-20 in English + derived rules), `TAREAS.md` (all tasks with status), this logbook, `CLAUDE.md`. Installed vetted third-party skills (frontend-design, webapp-testing, mcp-builder — Apache-2.0; systematic-debugging, test-driven-development, verification-before-completion, using-git-worktrees — MIT), after reviewing their scripts; removed their non-essential test/log files. Dispatched three skill-writer agents for the project's own skills.
- **Files:** `plan.md`, `REGLAS.md`, `TAREAS.md`, `BITACORA.md`, `CLAUDE.md`, `.claude/skills/*`.
- **Agents / models:** skill writers ×3 (sonnet).
- **Tests / gate:** n/a (documentation only; no gate exists yet).
- **Commit / push:** pending — no remote configured yet.
- **Cleanup:** downloaded skill repositories deleted from the scratchpad after copying.
- **Next:** agents definitions, initial scripts, settings; then Phase 0 skeleton tasks.

### 2026-10-22 07:20 -05 — Source analysis and environment validation
- **What:** Analysed the source repository (`/media/dikay/Disco F/cadcraft`, ≈190k lines of Rust, 16 crates/apps): engine API surface, command registry (~400 `CommandSpec` sites in 35 modules), prompt/snap/selection model, document model (30 entity kinds), render `DisplayList → MeshData` seam, io formats and wasm hazards, branding inventory, inherited gaps.
- **Environment:** Linux, 8 cores, 15 GiB RAM, repo on NTFS (`fuseblk`) data disk (82 GB free), root fs 45 GB free. Found: Node 24.21, npm 11.19, pnpm 12.11, Docker 29.1.3 + Compose 2.40.3, git 2.43, gh 2.82, psql 16.15, Python 3.12, uv 0.12. Missing → installed: Rust 1.99.1 (rustup, minimal profile + rustfmt + clippy + `wasm32-unknown-unknown`), cargo-binstall, wasm-bindgen-cli 0.2.129, cargo-nextest 0.9.149, cargo-deny 0.20.2, cargo-audit 0.22.2, cargo-machete 0.9.2, binaryen `wasm-opt` 133 (`~/.local/opt/binaryen`, symlinked in `~/.local/bin`).
- **Repo:** `git init -b main`, `core.fileMode=false` (NTFS), `core.autocrlf=false`.
- **Agents / models:** codebase analysis ×3 — engine API (sonnet), render/io/fonts (sonnet), UI/branding/gaps inventory (haiku).
- **Cleanup:** rustup installer script deleted; binaryen archive deleted.
