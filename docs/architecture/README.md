# Architecture of BidCad

State: 2026-12-25. This folder describes BidCad for somebody who has never seen it: what it is made of, how it runs, and what happens step by step. Why it is made this way stands in the [decision records](../adr/README.md).

**The most important thing first: the page is built, the server is not.** Today BidCad runs in the browser without accounts and keeps files on the computer of the person. Accounts, keeping drawings on our server, the AI in the open tab and paying are decided and partly begun: the database is written, the program that uses it is not. Every document marks this with one of three words:

| Word | It means |
|---|---|
| **Built** | In `main`, and it works |
| **In progress** | Written or being written on a branch, not in `main` |
| **Designed** | Decided on paper |

## The set

```mermaid
flowchart TB
  glossary["glossary<br/>what the words mean"]
  overview["overview<br/>the parts"]
  processes["processes<br/>what happens"]
  states["states<br/>what things go through"]
  data["data model"]
  screens["screens and rights"]
  operation["operation"]
  security["security"]
  tests["tests"]
  glossary --> overview --> processes --> states
  states --> data
  states --> screens
  states --> operation
  data --> security
  screens --> security
  operation --> security
  security --> tests
```

The arrows show what to read before what. The upper four are here. The lower five are still to come.

### Here now

| Document | What it answers | For whom |
|---|---|---|
| [glossary.md](glossary.md) | What does this word mean? Which word do we use? | Everybody, and everybody who writes |
| [overview.md](overview.md) | What is BidCad made of? What runs on the computer of the person, what on our server? Who talks to whom? Which code may use which? | Everybody |
| [processes.md](processes.md) | What happens when somebody logs in, draws, loses the network, pays, leaves? What if it breaks in the middle? | Everybody; the table at the head of each process needs no technical knowledge |
| [states.md](states.md) | Which states can a session, a drawing, an order have, and how does it get from one to the next? | Who builds or tests it, who helps customers |
| [resources.md](resources.md) | Who provides computing time and storage? What is kept, and for how long? | Who decides, who operates |
| [server-baseline.md](server-baseline.md) | What was free on the server on 2026-12-24? | Who operates |

### Still to come

| Document | What it will answer | Written by |
|---|---|---|
| `data-model.md` | Which tables, what belongs together, in which order they are locked, how long each thing stays | `backend-engineer` |
| `screens-and-rights.md` | Which screens there are, how one gets from one to the next, who may do what | `frontend-engineer` |
| `operation.md` | Where everything runs, how a new version gets there and back, alarms, what to do in a fault | `devops-engineer` |
| `security.md` | What is worth protecting, who might attack, which wall holds what | `security-auditor` |
| `tests.md` | Which test proves which promise, what is tested by hand | `test-engineer` |

Two more come with the branches that build them: `drawing-records.md` (the exact form of a record, a version and the digest, P15.5a) and `storage-figures.md` (how much a history takes, measured, P15.23a).

## In which order to read

**New here:** [glossary](glossary.md), only its first table → [overview](overview.md) → [processes 2 to 6](processes.md#2-log-in) → the rest when it is needed.

| You want to | Read |
|---|---|
| Understand it as somebody who does not program | [overview 1 and 2](overview.md#1-bidcad-and-what-is-around-it), then the first table of each [process](processes.md) |
| Work on the engine | [overview 5 and 6](overview.md#5-inside-a-tab), [protocol.md](../protocol.md), [ADR-0002](../adr/0002-engine-worker-and-offscreen-canvas.md), [ADR-0005](../adr/0005-crash-containment.md), [ADR-0007](../adr/0007-3d-engine.md) |
| Work on the page | [overview 4 to 6](overview.md#4-who-talks-to-whom-and-with-what), [processes](processes.md), [states 2](states.md#2-place) |
| Work on the server | [overview 7](overview.md#7-what-holds-the-hard-promises), [processes](processes.md), [states](states.md), then [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) in full |
| Operate it | [resources.md](resources.md), [server-baseline.md](server-baseline.md), [process 19](processes.md#19-our-server-restarts), [ADR-0011](../adr/0011-hosting.md) |
| Set up a computer to develop | [dev-setup.md](../dev-setup.md) |

## Which text counts when two disagree

1. [REGLAS.md](../../REGLAS.md), the rules of the owner.
2. The [decision records](../adr/README.md), the newer before the older. For what is kept and who computes, [resources.md](resources.md) counts before [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md); the record says so itself.
3. [docs/legal](../legal/README.md) for words that customers accept or read before they pay.
4. This folder. It explains; it decides nothing.

For what is **built**, the code counts. If a document says something else, the document is wrong and is corrected.

## How these documents are written

- English, plain words, short sentences. One word for each thing, from the [glossary](glossary.md).
- State each part: built, in progress or designed. When something changes from one to the other, the document changes in the same delivery.
- No figure without its source. No estimate of time.
- A decision is linked, not copied.
- Diagrams are Mermaid, about twelve boxes at most, without colours of their own because they would fail in the dark theme. **The text beside a diagram says the same,** for people who cannot see it.
- No names of persons, addresses of servers, or names of other products.

**Check the diagrams** before delivering:

```sh
node scripts/check-diagrams.mjs          # every diagram in docs/
node --test scripts/check-diagrams.test.mjs
```

It reads every diagram in `docs/` and fails when one is not written in the small part of the language that is known to work. It does not see whether a diagram looks good: look at it once on GitHub, in the light and in the dark theme.
