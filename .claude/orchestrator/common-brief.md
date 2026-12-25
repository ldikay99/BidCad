# Common part of every brief (read it once)
FIRST: `git merge main` in your worktree if its HEAD is older than main.
READ: CLAUDE.md, REGLAS.md (R-44 and the rules your task names), skills parallel-agent-protocol, resource-hygiene and those of your area.
HEAVY WORK: every build, test run, render, measurement and browser run goes as `~/.cache/bidcad/bin/heavy COMMAND...` (three at a time on the machine, each at full speed; it sets priority, cores and jobs). No own waiting loops.
THE BOX (new 2026-12-25, REGLAS D-18): `heavy` closes everything a command leaves behind when it ends or is stopped. A server or browser needed by several commands is started inside the same command. Repeated tests that force writes to the disk (fsync) run in /dev/shm, under 500 MB, deleted afterwards; the real disk gets one round at the end. Open a browser only for what needs one.
SHORT COMMANDS (`cargo check` of one crate with a warm target, one test file, a typecheck): `HEAVY_LIGHT=1 ~/.cache/bidcad/bin/heavy COMMAND...`: a lane of its own, one at a time, stopped after 150 s. Not for builds, browsers or measurements.
BUILDS: `export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/<task> RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache CARGO_INCREMENTAL=0`. `cargo check -p` while writing, then only the tests of what you touched. The browser engine: `cargo xtask wasm` (see its help for the development build).
TESTS (hard rule R-44): only unit tests and tests affected by what you touch. Never a complete suite: no scripts/gate.sh, no whole e2e run, no whole workspace.
MEASURING ON THE GRAPHICS CARD: one at a time, and wait for the card BEFORE taking a heavy turn, never inside it: `flock -w 3000 ~/.cache/bidcad/card.lock ~/.cache/bidcad/bin/heavy bash your-script.sh || echo "card still in use"` (no flock line inside the script). Keep a card run under 6 minutes. Times taken without the lock do not count.
BROWSER: own dev server on a port other than 47310 (the owner's live server: never touch it), stopped at the end; Playwright `--workers 1`, chromium. Look at your own pictures with a critical eye and correct what looks wrong before reporting.
SCRATCH: only ~/.cache/bidcad/work/<task>/. Never touch processes you did not start. Stop if free disk is under 8 GB. Owner's files (~/Descargas): copy, never change.
RULES: English only in code and commits; no unwrap/expect/panic/unsafe in production Rust; no third-party branding or product references, no AI credits, no Co-Authored-By; commit body one line and the date (`date '+%Y-%m-%d %H:%M %Z'`); do not edit BITACORA.md, TAREAS.md, REGLAS.md, CLAUDE.md; do not push.
TEXTS: English only, natural and short; no time on translations (R-43); `node packages/i18n/scripts/check.ts`, biome and typecheck clean. Everything is a command: the interface calls the engine, an AI can do the same by JSON, documented in docs/3d-model-document.md and docs/3d-with-ai.md.
FINISH EARLY: a good part that is done and proven is handed over at once; further ideas go to follow-ups.
CLEANUP before reporting (target directory, processes, scratch; keep proof/). REPORT: handoff template of parallel-agent-protocol, short.
EVERY RUN HAS AN END: `timeout 600` (or less) around each test run, build of a test and browser group, output into a file and not through `tail`. A run that hangs holds a turn for everybody, and it is a finding: look for the loop before you start it again (2026-12-25: a hang was a real endless loop in the file storage).

## Commands that stop for ever
`rm` with a variable (`rm -f $W/*.done`, `rm -rf "$D"`) is held by the safety check, which asks a person: nobody is there, and you hang without a message (P15.14a lost seven hours on 2026-12-25). Write the full literal path of your own file or folder, one by one.
