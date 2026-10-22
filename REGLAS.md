# REGLAS — Owner Rules

> These are the project owner's rules. They are obeyed **literally**, by the orchestrator and by every agent, and they **override** `plan.md`, skills, agent definitions and any default behaviour. The owner writes in Spanish; every rule is recorded here in English. Rules are never deleted — only superseded explicitly by the owner (mark the old rule `SUPERSEDED by R-xx`).
>
> Format: `R-<nn>` · date recorded · rule.

## 1. Product and scope

- **R-01** · 2026-10-22 · BidCad is a complete replacement for AutoCAD-class desktop CAD, delivered as a **complete, functional, real web application**. Not a demo, not a prototype, not a mock.
- **R-02** · 2026-10-22 · BidCad is built from the source repository at `/media/dikay/Disco F/cadcraft`, converted to a full web format, inside `/media/dikay/Disco F/BidCad`.
- **R-03** · 2026-10-22 · **No credits to the source project's authors or any third party** in the product: no names, logos, links, About-window credits, contributor lists, brand assets or marketing mentions. (Legally mandatory licence texts are kept only in `LICENSES/THIRD_PARTY_NOTICES.md`, never shown in the UI, README or marketing — see plan.md §2.5.)
- **R-04** · 2026-10-22 · **No Next.js** (too slow for development). **No PHP.**
- **R-05** · 2026-10-22 · Choose the fastest and most robust language, libraries and approach; document the analysis (plan.md §3).

## 2. Language

- **R-06** · 2026-10-22 · **Everything in the repository is in English**: code, comments, docs, plans, logs, task lists, agent definitions, skills, prompts written to agents, commit messages. The owner writes in Spanish because it is their language; that does not change this rule.

## 3. Planning and tracking files

- **R-07** · 2026-10-22 · `plan.md` is the complete, detailed, structured plan (phases, repository structure, all tasks per phase). Agents follow it. **No time or hour estimates** of any kind anywhere.
- **R-08** · 2026-10-22 · `BITACORA.md` logs **every change and everything pushed**, day by day, with **date and time**, to keep full context and allow follow-up.
- **R-09** · 2026-10-22 · `REGLAS.md` (this file) records **every rule the owner gives**, to be obeyed to the letter.
- **R-10** · 2026-10-22 · `TAREAS.md` holds every phase and task; a task is ticked as done **only when it is really done** (merged, tested, full gate green, pushed).

## 4. Agents, skills and models

- **R-11** · 2026-10-22 · `.claude/` holds **all specialized agents**, each defined in detail.
- **R-12** · 2026-10-22 · Download every skill the project needs for a complete web product, and create our own specific, detailed skills. All skills in English.
- **R-13** · 2026-10-22 · **Always set the model explicitly for every task; never inherit the orchestrator's model.** Research → small model (**haiku**). Simple/standard programming → medium model (**sonnet**). Complex work → a model able to solve it (**opus**). Every `Agent` call passes `model` (or uses an agent whose definition pins it).

## 5. Environment and tools

- **R-14** · 2026-10-22 · Validate the environment and the tools. If a tool is present, use it. If it is missing, **download and install it**.

## 6. Parallel agents, resources and cleanup

- **R-15** · 2026-10-22 · When agents work in parallel and when the project is dockerized, **every agent and the orchestrator clean up the resources they used**: no temp files left behind; free RAM from whatever is no longer used; kill orphan/zombie shells and processes; use device resources and storage efficiently; always clear caches that are no longer useful.
- **R-16** · 2026-10-22 · Parallel agents run **only their individual (scoped) tests — never the full gate/suite**.
- **R-17** · 2026-10-22 · The orchestrator **always merges** each agent's changes, and runs the **complete validation (full gate)** before pushing — **only when no agent is modifying the main project**.
- **R-18** · 2026-10-22 · If the gate/suite is **green → push**. If not → **send the instructions back to the agent** to fix, and repeat.

## 7. Code and dependencies

- **R-19** · 2026-10-22 · Libraries **always up to date** (latest stable), **without vulnerabilities**.
- **R-20** · 2026-10-22 · Code always current and working. **No excuses.**

## 8. Communication, environment and delivery (recorded 2026-10-22 07:40)

- **R-21** · 2026-10-22 · Do **not** stop to give the owner checkpoints, progress reports or summaries. Work continuously until **absolutely everything is done**, then stop **once** for a single **final checkpoint**. Summaries and instructions are communication between the orchestrator and its agents only — never addressed to the owner mid-way.
- **R-22** · 2026-10-22 · Do **not dockerize the project yet** (no Dockerfiles/images/containers for BidCad's own apps). Docker **is** used for whatever services the project needs (databases, etc.).
- **R-23** · 2026-10-22 · Run the project on **localhost**; analyze which ports are available on the machine before choosing them (other projects are running on this machine).
- **R-24** · 2026-10-22 · Work well: analyze before acting.

---

## Derived operating rules (from the above, binding)

- **D-01** (from R-13) · The model table in `plan.md` §8.1 is binding; a task harder than its class is re-dispatched to a stronger model, never silently continued.
- **D-02** (from R-15/R-16) · Each parallel agent works in its own git worktree with a private `CARGO_TARGET_DIR` on the Linux filesystem and deletes it when done; Docker resources carry the label `com.bidcad.project=bidcad` and only labelled resources are ever pruned.
- **D-03** (from R-17/R-18) · Only the orchestrator runs `scripts/gate.sh`, commits to `main`, pushes, and edits `BITACORA.md`, `TAREAS.md` and `REGLAS.md`.
- **D-04** (from R-03) · `cargo xtask branding` must report zero findings outside `LICENSES/`.
- **D-05** (from R-06) · Any non-English text found in the repository (outside i18n catalogs for non-English locales) is a defect.
- **D-06** (from R-21) · Owner-facing messages: only the final checkpoint. Owner decisions still pending are resolved with documented defaults (plan.md §11) instead of stopping; the final checkpoint lists them.
- **D-07** (from R-22) · `docker/compose.yaml` contains **services only** (PostgreSQL, dev mail catcher). BidCad's web app, server and CLI run natively on the host. Production images (P12.4) are deferred until the owner asks.
- **D-08** (from R-23) · BidCad port block (verified free on 2026-10-22; other projects occupy 3000, 4000, 5199, 5433–5441, 6380, 8080–8099, 54321–58080): web dev **47310**, web preview/E2E **47311**, API server **47320**, PostgreSQL (container 5432) **47332**, dev SMTP **47325**, dev mail UI **47326**. All bound to `127.0.0.1`. Scripts check the port is free before starting and fail clearly otherwise.
- **D-09** (from R-23 + machine load) · Many other projects' containers run on this machine (≈ 9 GB RAM in use): at most **3** specialist agents in parallel, `CARGO_BUILD_JOBS=3` each.
