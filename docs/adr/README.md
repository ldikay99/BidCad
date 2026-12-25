# Architecture Decision Records

Each record captures one architectural decision: the context, the decision, the alternatives that were rejected and why, the consequences, and how we verify that the decision works. [plan.md](../../plan.md) describes what we build; these records explain why it is built this way. [REGLAS.md](../../REGLAS.md) overrides both.

## Index

| ADR | Title | Status | Date |
|---|---|---|---|
| [0001](0001-technology-stack.md) | Technology stack | Accepted | 2026-10-22 |
| [0002](0002-engine-worker-and-offscreen-canvas.md) | Engine worker, OffscreenCanvas rendering and the StateDelta protocol | Accepted | 2026-10-22 |
| [0003](0003-rebrand-and-dependency-policy.md) | Rebrand and dependency-licence policy | Accepted | 2026-10-22 |
| [0004](0004-collaboration-model.md) | Collaboration model | Accepted | 2026-10-22 |
| [0005](0005-crash-containment.md) | Crash containment and the wasm panic strategy | Accepted (re-evaluated on toolchain bumps and by P2.4) | 2026-10-22 |
| [0006](0006-local-runtime-and-ports.md) | Local runtime, services and ports | Accepted | 2026-10-22 |
| [0007](0007-3d-engine.md) | The 3D engine | Accepted | 2026-12-22 |
| [0008](0008-gpu-path-tracer.md) | The path tracer on the graphics card | Accepted | 2026-12-22 |
| [0009](0009-web-accounts-sessions-and-ai.md) | BidCad on the web: accounts, one place at a time, saving, AI connection, companies and subscriptions | Accepted | 2026-12-24 |
| [0011](0011-hosting.md) | Hosting: how BidCad stands on the company's server, and how a new version gets there | Proposed | 2026-12-24 |

## Writing a record

- File name: `NNNN-kebab-title.md`, numbered in order, never renumbered.
- Sections, in this order: **Status**, **Context**, **Decision**, **Alternatives considered** (each with why it was rejected), **Consequences**, **Verification** (how we will know it works), then **References**.
- Status is one of `Proposed`, `Accepted`, `Superseded by ADR-NNNN` or `Deprecated`. An accepted record is not rewritten; a changed decision gets a new record that supersedes it, and the old one only gains the "Superseded by" line. Measurements that confirm a decision may be appended as a dated amendment.
- Every fact is verified against the code, the reference repository or primary documentation, and cited; versions and browser data carry the date they were checked.
- Records are product documents: English only, no time estimates, and they follow the branding rules of [ADR-0003](0003-rebrand-and-dependency-policy.md) (they describe forbidden-name categories but never spell the names; the reference repository is called "the reference repository").
- Changes to `plan.md` that a record implies are proposed to the orchestrator, who owns that file.
