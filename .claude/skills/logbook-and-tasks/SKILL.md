---
name: logbook-and-tasks
description: Use whenever the orchestrator must record a change, merge, gate result or push in BITACORA.md, tick or update a task in TAREAS.md, or store a new owner rule in REGLAS.md. Specialists use it only to know what to put in their report, because they never edit these three files.
---

# Logbook, Tasks and Rules

Three governance files at the repo root, all written in **English**:

| File | Purpose | Edited by |
|---|---|---|
| `BITACORA.md` | Dated log of every change, merge and push, day by day with date and time | orchestrator only |
| `TAREAS.md` | Phases and tasks (ids `P<phase>.<n>` from `plan.md` §6), ticked only when truly done | orchestrator only |
| `REGLAS.md` | The owner's rules, obeyed literally; highest priority after the owner's live instructions | orchestrator only |

Specialists NEVER edit them. They put what is needed in the handoff report (see `parallel-agent-protocol`); the orchestrator
transcribes it. Merge conflicts in these files are therefore impossible by design.

---

## 1. BITACORA.md

### 1.1 File layout

```markdown
# BidCad Logbook

> Every change, merge, gate run and push, newest first within each day. Times are local (see the timezone in each entry).

## 2026-10-22

### 2026-10-22 18:42 -05 — Merge P0.4 root workspace skeletons
- **What changed:** ...
- **Files:** ...
- **Commits:** ...
- **Gate:** ...
- **Push:** ...
- **Agents/models:** ...

### 2026-10-22 15:03 -05 — Environment validated and installed
...

## 2026-10-21
...
```

Rules:
- One `## YYYY-MM-DD` section per day. Days are in descending order (newest day first, directly under the intro).
- Inside a day, entries are in descending time order: **the newest entry goes at the top of the current day section**.
- If today's section does not exist, create it above the previous day's section.
- Entries are never rewritten or deleted. A mistake is corrected with a new entry that references the earlier one ("correction to 15:03 entry").
- English only. No emojis. No secrets, tokens, passwords or private URLs.

### 1.2 Timestamp

Always take the real time from the machine; never invent or round it:

```bash
date '+%Y-%m-%d %H:%M %Z'
```

The heading format is exactly: `### YYYY-MM-DD HH:MM TZ — <title>` (em dash, one space each side). Example: `### 2026-10-22 18:42 -05 — Merge P0.4 root workspace skeletons`.
If `%Z` prints a numeric offset only, keep it as printed.

### 1.3 Entry format (all fields; write `none` or `n/a` rather than omitting)

```markdown
### 2026-10-22 18:42 -05 — <short title in imperative or noun form>
- **What changed:** <1-4 sentences: behaviour/user-visible effect, task ids P<phase>.<n>>
- **Files:** <key files/dirs, grouped; counts for large changes, e.g. "crates/geom (new, 12 files)">
- **Commits:** <short hashes + subject lines; merge commit hash>
- **Gate:** <green | red (stage: clippy; sent back) | skipped stages: <list>> — log: <path or "kept in $HOME/.cache/bidcad/logs/...">
- **Push:** <pushed to origin/main as <hash> | not pushed: <reason, e.g. no remote yet>>
- **Agents/models:** <agent (model), agent (model), orchestrator (model)>; escalations: <none | from -> to + reason>
- **Cleanup:** <cleanup.sh --gate result in one line>
- **Notes:** <deviations, follow-ups, requested owner decisions> (optional)
```

Write an entry for each of these events:
1. Environment validation or installing a tool (P0.1 style): tool, version.
2. Each merge into `main` with its gate result.
3. Each push (can share the merge entry if same moment; push time = time of the push).
4. A red gate and the send-back (what failed, which agent got the instructions).
5. Dependency upgrades (`deps:` commits) with before/after versions.
6. Governance edits (new rule recorded, plan change approved by owner).
7. Escalations of a task to a stronger model.
8. Cleanup runs of significance (`--deep`).

### 1.4 How to add an entry (procedure)

```bash
cd "/media/dikay/Disco F/BidCad"
TS=$(date '+%Y-%m-%d %H:%M %Z'); DAY=$(date '+%Y-%m-%d')
grep -n "^## $DAY" BITACORA.md || echo "today's section missing: create it above the newest existing day"
```
Then use the Edit tool to insert the new entry directly under `## <DAY>` (above existing entries of that day).
Hashes must be real: `git log --oneline -n 5`, `git rev-parse --short HEAD`. Take them after the commit exists.
Commit the logbook update together with the task tick in the same commit as the push, or in a `docs(log):` commit right after.

Pitfall: the push hash that appears in the entry cannot include the entry itself. Log the hash of the merge/work commit, and
write "push: pushed (origin/main at <hash>)" with the hash that was pushed before the log commit; the log commit follows.

---

## 2. TAREAS.md

### 2.1 Layout

Mirror `plan.md` §6 exactly: one heading per phase with its goal, then one line per task, ids unchanged.

```markdown
## Phase 1 — Core import, rebrand and modernization
Goal: ...

- [x] P1.1 Copy core crates ... — rust-core-engineer — done 2026-10-25 (merge 3fa91c2, gate green, pushed)
- [~] P1.2 Rename crates ... — rust-core-engineer (agent/P1.2, opus) — started 2026-10-25
- [ ] P1.3 Remove external git dependencies ... — rust-core-engineer
- [ ] P1.4 ...
```

Rules:
- Task ids `P<phase>.<n>` come from `plan.md` and are never renumbered or reused. New tasks discovered later get the next free number in the phase, are added to `plan.md` §6 in the same change (owner-approved when scope changes), and noted in the logbook.
- Never delete a task. If it is cancelled, mark `[-]` with the reason and date; the owner decides cancellations.
- Sub-tasks (acceptance sub-items) may be indented checkboxes, but the parent is ticked only when all children are `[x]`.

### 2.2 State machine

| State | Marker | When | Annotation |
|---|---|---|---|
| Open | `[ ]` | not started | agent class (from plan) |
| In progress | `[~]` | the moment the agent is dispatched | agent name, model, branch, start date |
| Done | `[x]` | ONLY after: branch merged into `main` + full gate green + push done (or explicitly "push pending: no remote" if the remote does not exist yet; then the owner decision is listed and it is ticked `[x]` only when the owner accepts that in REGLAS/plan) | completion date `YYYY-MM-DD`, merge hash, "gate green" |
| Blocked | `[!]` | waiting for an owner decision or external input | what is needed |
| Cancelled | `[-]` | owner decided | reason + date |

Transitions:
- `[ ]` -> `[~]` at dispatch (orchestrator edits right before the `Agent` call).
- `[~]` -> `[x]` only in the "gate green + push" step.
- `[~]` -> `[ ]` if the agent failed irrecoverably and the work was discarded (note in logbook).
- A red gate leaves the task `[~]` while the agent fixes it.

### 2.3 Never tick unverified work

Before writing `[x]`, the orchestrator must be able to show:
1. The merge commit exists on `main` (`git branch --contains <hash>`).
2. The full `scripts/gate.sh` for that merge ended green (log path in the entry).
3. Acceptance criteria in the brief were each verified (handoff report + the orchestrator's own spot checks: run or read the key tests, confirm files exist).
4. The push happened (or the remote does not exist and this is stated).
Stubs, `todo!`, skipped tests, SKIP gate stages that actually cover the work, or "works on my machine" mean the task stays `[~]`.
When a gate stage printed `SKIP (not present yet)` for something the task was supposed to create, the task is not done.

### 2.4 Procedure

```bash
grep -n "P1\.2" TAREAS.md          # find the line
date '+%Y-%m-%d'                   # date for the annotation
```
Edit only the task line. Keep the line short; details belong in the logbook. Update the phase summary count if present
(`Progress: 3/11`). Never reorder tasks.

Phase completion: when every task of a phase is `[x]`, add `Phase complete: YYYY-MM-DD` under the heading and log it.

---

## 3. REGLAS.md

Holds the owner's rules. They are binding and obeyed **literally**. Rules never get removed; only the owner can supersede one
explicitly, and the old rule stays with a "Superseded by rule N on <date>" note.

### 3.1 Layout

`REGLAS.md` already exists and is the canonical format. Rules are grouped by topic and numbered `R-<nn>`, followed by derived
operating rules `D-<nn>` (binding consequences of owner rules, each citing its source rule):

```markdown
- **R-21** · 2026-10-23 · <the owner's rule, translated to English verbatim in meaning>.
```

### 3.2 When and how to add a rule

Trigger: the owner states a new rule, preference, prohibition or process requirement ("always...", "never...", "from now on...",
"every agent must..."). The orchestrator appends it immediately, in the same session turn, before acting on it.

Steps:
1. Translate to English **verbatim in meaning**: do not soften, generalize, or add interpretation. If the original is ambiguous, quote the original phrase in a trailing note `(original: "...")` and ask the owner to confirm.
2. Take the next free `R-<nn>` number (never renumber) and the date `YYYY-MM-DD`.
3. One rule per number; split compound statements only if the owner stated them separately.
4. Add it under the matching topic section (or a new section). Never edit earlier rules except to add `SUPERSEDED by R-<nn> (YYYY-MM-DD)` when the owner explicitly replaces one.
5. If the rule has binding operational consequences, add a `D-<nn>` derived rule citing it.
6. Add a logbook entry "Rule R-<nn> recorded" (title includes the rule's gist).
7. If a rule changes how agents work, update the relevant skill, agent definition or `CLAUDE.md` in the same change and mention it in the log.
8. Never record rules the owner did not state (your own best practices go in skills or `plan.md`, not in `REGLAS.md`).

### 3.3 Conflicts

Order of precedence: owner's live instruction > `REGLAS.md` > `plan.md` > skills > agent definitions. When a plan or skill
contradicts a rule, follow the rule, then fix the plan/skill and log it.

---

## 4. Orchestrator routine (per merge cycle)

```text
1. date '+%Y-%m-%d %H:%M %Z'                        -> timestamp for the entry
2. verify merge + gate green + push                 -> evidence
3. TAREAS.md: [~] -> [x] with date, merge hash
4. BITACORA.md: new entry at the top of today's section
5. commit "docs(log): P<phase>.<n> merged and pushed" (or fold into the merge commit if not yet pushed)
6. push
7. resource cleanup (resource-hygiene) and last log line "Cleanup: ..."
```

## 5. Specialist report contributions

Specialists give the orchestrator, in the handoff report, the inputs for these files: commit hashes, tests run and results,
files changed, deviations, new rules they believe the owner implied (as a question, not as a recorded rule), agents/models used.

## 6. Pitfalls

- Using the wrong time (guessing) -> always run `date`.
- Putting new entries at the bottom or in the wrong day section.
- Ticking a task when the agent said "done" but the gate has not run.
- Ticking P-tasks for work that only passed scoped tests.
- Recording a rule paraphrased into something weaker or stronger than the owner's words.
- Editing these files from a worktree branch (causes conflicts); always edit on `main` as the orchestrator.
- Writing Spanish text in the repo: the owner's rules are translated to English; the file names (`BITACORA`, `REGLAS`, `TAREAS`) stay as the owner named them.
- Listing secrets, tokens or personal data in the logbook.
