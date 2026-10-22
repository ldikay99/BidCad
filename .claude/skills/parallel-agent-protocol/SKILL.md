---
name: parallel-agent-protocol
description: Use when the orchestrator dispatches, merges or gates work done by one or more specialist agents, and when any specialist agent starts, runs or reports a task. Encodes plan.md §7 (quality gate), §8 (agent model and orchestration) and §9 (resource hygiene).
---

# Parallel Agent Protocol

This skill is binding for the **orchestrator** (the main Claude Code session) and for **every specialist agent**.
It implements `plan.md` §7, §8 and §9. If anything here conflicts with `REGLAS.md`, `REGLAS.md` wins. If it conflicts
with `plan.md`, stop and ask the orchestrator/owner; do not improvise.

Golden rules (owner's rules, obey literally):

1. Validate the environment and tools first. Use what is installed; if something is missing, download and install it.
2. Specialists run ONLY their own scoped tests. They NEVER run `scripts/gate.sh` or the full workspace suite.
3. The orchestrator merges each agent's changes, one at a time, and runs the FULL gate only when no agent is modifying the main project. Green gate: push. Red gate: send instructions back to the agent.
4. Every task is dispatched with an explicitly chosen model. Never inherit the orchestrator's model.
5. Everyone (every agent and the orchestrator) cleans the resources they used (see the `resource-hygiene` skill).
6. Everything written in the repo is English. Libraries are latest stable with no vulnerabilities (see `dependency-hygiene`).

---

## 1. Machine facts that shape the protocol

- Linux, 8 cores, 16 GB RAM. The repo lives on an NTFS (fuseblk) disk mounted at `/media/dikay/Disco F`.
- NTFS is slow for `target/` trees and has no real Unix permissions. Therefore:
  - `CARGO_TARGET_DIR` MUST point to the Linux filesystem: `$HOME/.cache/bidcad/targets/<task-id>`.
  - `git config core.fileMode false` must be set in the repo and in every worktree.
  - Never put `target/`, `node_modules` caches or Playwright outputs inside the repo tree if avoidable; `.gitignore` covers what must be there.
- With several agents running, each uses `CARGO_BUILD_JOBS` <= 4 (never leave it unset). Total concurrent builds must keep RAM below ~12 GB; run at most 3 build-heavy agents at once on this machine.
- Docker resources always carry the label `com.bidcad.project=bidcad`.

---

## 2. Orchestrator procedure

### 2.1 Pre-flight (every session start and before each dispatch wave)

```bash
cd "/media/dikay/Disco F/BidCad"
git status --short | head -20               # main tree must be clean before dispatching
git config core.fileMode false
git worktree list                           # no stale worktrees from old waves
scripts/cleanup.sh --check                  # no leftover processes/targets/containers
df -h "$HOME" "/media/dikay/Disco F" | cat  # enough free space (>= 20 GB on $HOME)
free -h
command -v cargo rustc node pnpm docker wasm-bindgen wasm-opt cargo-nextest cargo-deny cargo-audit cargo-machete
```

Missing tool = install it (rustup / cargo install --locked / corepack / apt as appropriate), then record it in `BITACORA.md`.
Do not proceed with a half-validated environment.

### 2.2 Picking tasks from TAREAS.md

1. Read `TAREAS.md` top to bottom. Candidates are tasks marked `[ ]` whose prerequisites (earlier tasks in the same phase, or phase gating in plan.md §6) are `[x]`.
2. Choose tasks that are **independent**: their owned file sets do not intersect (see 2.4) and neither consumes the other's output.
3. Prefer: unblockers first, then critical-path tasks, then cheap haiku tasks to fill idle capacity.
4. Limit the wave: at most 3 build-heavy agents (Rust compile, wasm, Playwright) + any number of light agents (docs, research, i18n).
5. Mark each chosen task `[~]` with the agent name (see `logbook-and-tasks`). Only the orchestrator edits `TAREAS.md`.

### 2.3 Model selection (plan.md §8.1) — always pass `model` explicitly

| Work type | Model | Agents |
|---|---|---|
| Research, lookups, inventories, logs, translations, mechanical edits | `haiku` | `codebase-researcher`, `i18n-engineer`, `compliance-auditor`, `docs-writer` |
| Standard implementation (UI components, endpoints, tests, scripts, configs, dependency bumps, code review) | `sonnet` | `frontend-engineer`, `ui-designer`, `backend-engineer`, `devops-engineer`, `test-engineer`, `dependency-manager`, `code-reviewer`, `mcp-engineer` |
| Complex/critical (engine internals, WASM bridge, GPU, geometry algorithms, file formats, interaction state machines, collaboration, security, performance, architecture) | `opus` | `rust-core-engineer`, `wasm-bridge-engineer`, `gpu-renderer-engineer`, `cad-geometry-engineer`, `file-formats-engineer`, `cad-interaction-engineer`, `collaboration-engineer`, `security-auditor`, `performance-engineer`, `software-architect` |

Rules:
- The `model` parameter of the `Agent` call is mandatory even when the agent definition pins a model; this guards against inheritance.
- A `fork` inherits the orchestrator's model; do NOT use forks for BidCad task work. Use a named `subagent_type` plus an explicit `model`.
- When unsure of class: ambiguous between two tiers means take the higher one for correctness-critical code (engine, security, file formats), the lower one for throwaway work.

### 2.4 File ownership

Every brief lists the files/directories the agent **owns**. Rules:

- Two concurrent agents never own the same file or the same crate's `src/lib.rs`/`mod.rs` registration points.
- Shared registration files (root `Cargo.toml`, `pnpm-lock.yaml`, `Cargo.lock`, `docs/parity.md`, `TAREAS.md`, `BITACORA.md`, `REGLAS.md`) are owned by the orchestrator. Agents that need a change there say so in the handoff report ("requested shared-file changes").
- Lockfiles: an agent that must add a dependency does it in its worktree (lockfile diff is part of its branch) but tasks that touch the same lockfile are never run in parallel.
- An agent that finds it needs a file it does not own stops and reports; it does not edit it.

### 2.5 Writing the brief

Use this template verbatim; omit nothing. The brief is the agent's only context.

```text
TASK: P<phase>.<n> — <title from TAREAS.md>
MODEL: <haiku|sonnet|opus> (class: <research|standard|complex>)
WORKTREE: isolation=worktree, branch agent/P<phase>.<n>
READ FIRST: CLAUDE.md, REGLAS.md, plan.md §<sections>, skills: parallel-agent-protocol, resource-hygiene, <others>
GOAL: <1-3 sentences, what and why>
OWNED FILES (you may edit only these): <paths / globs>
READ-ONLY CONTEXT: <paths you may read but not edit>
ACCEPTANCE CRITERIA:
  1. <observable, testable>
  2. ...
SCOPED TEST COMMAND (the only tests you run):
  CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/P<phase>.<n> CARGO_BUILD_JOBS=4 scripts/test-scope.sh rust <crate> [filter]
  scripts/test-scope.sh ts <package> [file]
CONSTRAINTS: English only; no unwrap/expect/panic/unsafe in production Rust; no third-party branding; latest stable deps;
  never run scripts/gate.sh; never touch files you do not own; never push; never edit BITACORA.md/TAREAS.md/REGLAS.md.
CLEANUP: before reporting run scripts/cleanup.sh --agent P<phase>.<n> and paste its output.
REPORT: use the handoff template from the parallel-agent-protocol skill.
```

### 2.6 Dispatching

- Use the `Agent` tool with `isolation: "worktree"`, the explicit `model`, a short description, and the brief as prompt.
- Independent agents are launched in ONE message with several `Agent` calls so they run concurrently.
- The worktree is created by `isolation: "worktree"`; if the harness cannot, use `scripts/new-worktree.sh P<phase>.<n>` which:
  - runs `git worktree add -b agent/P<phase>.<n> ../BidCad-wt/P<phase>.<n> main`
  - sets `core.fileMode=false`
  - creates `$HOME/.cache/bidcad/targets/P<phase>.<n>` and prints the `export CARGO_TARGET_DIR=...` line.
- Do not poll agents in a loop; you are notified when they finish. Do not edit the main tree while agents run if any of them could conflict (see 2.7).
- Never fabricate or predict an agent's result.

### 2.7 Merge window

The main working tree is touched only when **no agent is modifying it**. Agents work in their own worktrees, so the
condition is: no agent is mid-merge/rebase against main and no other merge is in progress. Wait for the wave (or at least the
agents you are merging) to report; agents still running in worktrees are fine, but the orchestrator must not push while any agent
holds uncommitted shared-file requests you have promised to apply.

Merge procedure, ONE branch at a time, in dependency order:

```bash
cd "/media/dikay/Disco F/BidCad"
git status --short                       # must be clean
git fetch . 2>/dev/null || true
git log --oneline main..agent/P<phase>.<n>       # review the commits
git diff --stat main...agent/P<phase>.<n>        # confirm only owned files changed
# Reject (send back) if files outside the owned set changed.
git merge --no-ff agent/P<phase>.<n> -m "merge(P<phase>.<n>): <title>"
```

Conflicts: resolve yourself only if trivial (lockfiles: regenerate with `cargo update -w --locked`/`pnpm install`);
otherwise abort the merge (`git merge --abort`) and send the agent back with the conflict description.

### 2.8 Full gate

After each merge (or after a small batch of merges when they are independent and you accept bisecting on red), run:

```bash
export CARGO_TARGET_DIR="$HOME/.cache/bidcad/targets/gate"
export CARGO_BUILD_JOBS=6
scripts/gate.sh 2>&1 | tee "$HOME/.cache/bidcad/logs/gate-$(date +%Y%m%d-%H%M%S).log"
```

The gate order is fixed by plan.md §7.1: fmt, clippy `-D warnings`, nextest, wasm check + `cargo xtask wasm`,
xtask layers/assets/branding/types, deny/audit/machete, pnpm install/biome/typecheck/test/audit, web build, Playwright E2E,
cleanup. Stages whose project parts do not exist print `SKIP (not present yet)`; a skip is acceptable only when the
part really does not exist. A silent pass is a bug in the gate; report it.

### 2.9 Green: push

1. Write the `BITACORA.md` entry and tick `TAREAS.md` (see `logbook-and-tasks`). Ticks happen only now: merged + gate green + pushed.
2. `git add -A` only the intended files (check `git status`), commit with Conventional Commits and the attribution trailer required by the session.
3. `git push` (if the remote exists; if not yet, record "push: no remote yet" in the log; do not tick as pushed).
4. Remove merged worktrees and branches: `git worktree remove --force <path>`, `git branch -d agent/<task-id>`.
5. Run `scripts/cleanup.sh --gate` and the orchestrator checklist from `resource-hygiene`.

### 2.10 Red: send back (never fix silently what the agent should own)

1. `git merge --abort` if still in progress, otherwise revert the merge: `git revert -m 1 <merge-sha>` (or `git reset --hard <pre-merge-sha>` ONLY if nothing was pushed and nothing else was merged after).
2. Capture the failing stage and the exact output (last ~80 lines + the failing command).
3. Send the failure to the SAME agent with `SendMessage` (agent id/name from the original dispatch), keeping its context:

```text
GATE RED for P<phase>.<n> after merging agent/P<phase>.<n>.
Failing stage: <e.g. clippy>
Command: <exact command>
Output:
<paste of failing output>
What to do: <precise instruction: files, expected behaviour, test to add>
Rebase onto current main first: git rebase main (in your worktree).
Rerun ONLY your scoped tests, clean up, and send a new handoff report.
```

4. If the agent is no longer reachable, dispatch a new agent with the full brief plus the failure output.
5. Repeat merge -> gate until green. After 2 consecutive failures of the same class, escalate (section 5).
6. Log the red run in `BITACORA.md` (gate result: red, stage, action: sent back).

If the red is caused by the orchestrator's own integration (e.g. two independent merges interacting), the orchestrator fixes it
in a dedicated commit and logs it.

---

## 3. Specialist agent procedure

1. **Read** `CLAUDE.md`, `REGLAS.md`, the plan sections named in the brief, and this skill. Confirm cwd is your worktree: `git rev-parse --show-toplevel` and `git branch --show-current` must show `agent/<task-id>`.
2. **Environment**:
   ```bash
   git config core.fileMode false
   export CARGO_TARGET_DIR="$HOME/.cache/bidcad/targets/<task-id>"
   export CARGO_BUILD_JOBS=4
   mkdir -p "$CARGO_TARGET_DIR"
   ```
   Validate tools you need (`cargo`, `node`, `pnpm`...). If missing, install them and say so in the report.
3. **Tests first** when practical; every bug fix gets a regression test; every parser/JSON-param gets hostile-input tests.
4. **Work only on owned files.** Anything else: stop and ask in the report.
5. **Scoped tests only**:
   ```bash
   scripts/test-scope.sh rust <crate> [filter]
   scripts/test-scope.sh ts <package> [file]
   scripts/test-scope.sh e2e <spec>
   ```
   Never `scripts/gate.sh`, never `cargo test --workspace`, never `pnpm -r test`.
   Formatting/lint of your own files is allowed: `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `pnpm biome check <paths>`.
6. **Commit** in your branch with Conventional Commits, small and focused, English. Do not push. Do not edit `BITACORA.md`, `TAREAS.md`, `REGLAS.md`.
7. **Clean up** (`resource-hygiene`): kill your processes, delete temp files, delete your `CARGO_TARGET_DIR`, run `scripts/cleanup.sh --agent <task-id>`.
8. **Report** with the template below. Only then finish.
9. If the task is harder than the class you were given (see section 5), say so early, do not grind.

### Handoff report template (mandatory)

```text
HANDOFF P<phase>.<n> — <title>
Agent/model: <name> / <haiku|sonnet|opus>
Branch: agent/P<phase>.<n>  HEAD: <short sha>  commits: <count>
Status: DONE | PARTIAL | BLOCKED
Files changed (owned): <list with +/- counts>
Files outside ownership touched: none | <list + why>
Acceptance criteria:
  1. <criterion> — PASS (evidence: test name / command)
  2. ...
Scoped tests run: <exact command(s)> -> <result: N passed, 0 failed>
Not run (by design): full gate, workspace suite
New/changed dependencies: none | <name old->new, licence, size impact>
Requested shared-file changes for the orchestrator: none | <Cargo.toml member, docs/parity.md row, ...>
Follow-ups / known gaps: <list>
Owner-rule check: English only OK, no branding OK, no unwrap/unsafe OK
Resources cleaned: processes killed <list>; temp files removed <list>; target dir removed <yes/no>; docker <n/a|down -v done>
cleanup.sh --agent output: <paste>
```

---

## 4. Concurrency limits and memory discipline

- `CARGO_BUILD_JOBS` <= 4 per agent when several run; the orchestrator's gate may use up to 6 only when no agent is building.
- Do not run `cargo build` and `pnpm build`/Playwright concurrently in the same agent unless needed.
- Browsers (Playwright) one at a time; use `--workers=2` at most while other agents build.
- If `free -h` shows < 3 GB available or swap in use: pause new dispatches, ask running agents to finish, run `scripts/cleanup.sh --check`.

---

## 5. Escalation to a stronger model

Triggers (any one):
- The agent reports BLOCKED because of design complexity, not missing information.
- Two consecutive red gates for the same root cause.
- The diff touches engine internals, GPU, WASM boundary, concurrency, security or file-format logic while the agent is haiku/sonnet.
- The agent produces tests that pass for the wrong reason (mocks hiding the behaviour).

Procedure:
1. Do not let the weaker agent continue silently.
2. Re-dispatch the task (same task id, new attempt) with the next tier: haiku -> sonnet -> opus. Include the previous branch, its failing output and a summary of what was tried. Keep the same worktree branch if reusable (`git worktree add` on the existing branch) or branch from it.
3. Record in `BITACORA.md`: "escalated P<phase>.<n> from <model> to <model>: <reason>".
4. Never downgrade to save tokens when the work is correctness-critical.

---

## 6. Pitfalls

- Forgetting `model` on `Agent` -> inheritance of the orchestrator model. Always set it.
- Running `cargo` with the default `target/` on the NTFS disk: slow, huge, and left behind. Always set `CARGO_TARGET_DIR`.
- Agents committing `Cargo.lock`/`pnpm-lock.yaml` drift in parallel: serialize those tasks.
- Pushing while an agent is still mid-merge or a worktree has unmerged shared-file requests.
- Ticking `TAREAS.md` before the gate is green and the push happened.
- Using global docker prune or `pkill node` (kills unrelated work). Use label filters and PIDs you started.
- Leaving worktrees: `git worktree prune` and remove directories after merge.
- Treating an agent's "tests pass" as proof: the gate is the proof.
- Letting an agent edit governance files: only the orchestrator does.

## 7. Orchestrator wave checklist

- [ ] Pre-flight clean (tree clean, no stale processes/targets, disk and RAM OK)
- [ ] Tasks independent, owned files disjoint, `[~]` set
- [ ] Each `Agent` call has explicit `model`, `isolation: "worktree"`, full brief
- [ ] Reports received; cleanup output present in each
- [ ] Merge one at a time, only owned files changed
- [ ] Full gate green (log kept) or sent back with failing output
- [ ] BITACORA entry, TAREAS tick with date, commit, push, worktrees removed
- [ ] `scripts/cleanup.sh --gate` and orchestrator cleanup done
