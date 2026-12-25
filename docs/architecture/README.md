# Architecture of BidCad

State: 2026-12-25. **BidCad is a drawing program for plans that runs in the browser.** One draws in 2D, makes a 3D model of it, and gets prints, pictures and videos. This folder describes it for somebody who has never seen it: what it is made of, how it runs, and what happens step by step. Why it is made this way stands in the [decision records](../adr/README.md).

**The most important thing first: the page is built, the server is not.** Today BidCad runs in the browser without accounts and keeps files on the computer of the person. Accounts, keeping drawings on our server, the AI in the open tab and paying are decided and partly begun: the database is written, the program that uses it is not. Every document marks this with one of three words:

| Word | It means |
|---|---|
| **Built** | In `main`, and it works |
| **In progress** | Written or being written on a branch, not in `main` |
| **Designed** | Decided on paper |

The database is called built, although it comes into `main` only together with this folder.

**Signs you will meet everywhere:**

| Sign | It is |
|---|---|
| `main` | The common state of the source code. What is on a **branch** is not in it yet |
| R-90, D-17 | A rule of the owner, or a decision about how we work, in [REGLAS.md](../../REGLAS.md) |
| P15.2b | A task. What it is: [plan.md](../../plan.md). How far it is: [TAREAS.md](../../TAREAS.md) |
| ADR-0009 | A [decision record](../adr/README.md): what was decided, why, and what was turned down |
| N4 | A thing the law asks of the program, in [docs/legal](../legal/README.md#3-what-the-program-must-do-because-of-the-law) |
| Orchestrator | Whoever puts the work of all together. Nobody else runs all checks or delivers |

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

The arrows show what to read before what. The glossary comes first, then the parts, what happens, and what things go through. After that each of data, screens and operation can be read alone. `security` shows how all of it is protected and what is not, and `tests` how we know. **All of them are here.**

### Here now

| Document | What it answers | For whom |
|---|---|---|
| [glossary.md](glossary.md) | What does this word mean? Which word do we use? | Everybody, and everybody who writes |
| [overview.md](overview.md) | What is BidCad made of? What runs on the computer of the person, what on our server? Who talks to whom? Which code may use which? | Everybody |
| [processes.md](processes.md) | What happens when somebody logs in, draws, loses the network, pays, leaves? What if it breaks in the middle? | Everybody; the table at the head of each process needs no technical knowledge |
| [states.md](states.md) | Which states can a session, a drawing, an order have, and how does it get from one to the next? | Who builds or tests it, who helps customers |
| [data-model.md](data-model.md) | Which tables are there and what belongs together? In which order are they locked? Who may read what? How long does each thing stay, and what is left of a deleted account? | Who builds the server |
| [screens-and-rights.md](screens-and-rights.md) | Which screens are there, under which address, and how does one get from one to the next? Who may do what, and what does the page say? | Who builds or tests the page, who helps customers |
| [operation.md](operation.md) | Where does everything run? How does a new build get there and back? Which alarm means what, and what is to be done in a fault? | Who operates |
| [security.md](security.md) | What is worth protecting, and from whom? Which wall holds what, which test proves it, and what is not protected? | Who checks security, who decides |
| [tests.md](tests.md) | Which test proves which promise? What does nothing prove? What has to be looked at by hand? | Who builds or tests, who delivers |
| [resources.md](resources.md) | Who provides computing time and storage? What is kept, and for how long? | Who decides, who operates |
| [server-baseline.md](server-baseline.md) | What was free on the server on 2026-12-24? | Who operates |
| [storage-figures.md](storage-figures.md) | How much room does the history of a drawing take? Measured, with what is assumed marked | Who decides, who builds the storage |

**One more comes with the branch that builds it:** `drawing-records.md`, the exact form of a record, a version and the digest (P15.5a).

## In which order to read

Four readers, four ways. Each begins with the first table of the [glossary](glossary.md), because five words mean something else elsewhere: place, seat, workspace, membership, subscription.

**The owner, or anybody who decides and does not program**

1. [Overview, 1 and 2](overview.md#1-bidcad-and-what-is-around-it): what BidCad is and what runs where. Then [8](overview.md#8-the-weak-points-said-plainly): its weak points.
2. The table at the head of each [process](processes.md). It needs no technical knowledge.
3. [Security, 1](security.md#1-the-five-promises) and [9](security.md#9-what-is-not-protected): what we promise, and what nobody protects.
4. [Operation, 8](operation.md#8-what-is-still-open) and [screens, 7](screens-and-rights.md#7-what-is-still-open): what waits for a decision. [Resources](resources.md): what makes it cost money.

**A new programmer**

1. The whole [overview](overview.md), then [processes 2 to 6](processes.md#2-log-in) and [states](states.md).
2. [Tests, 1 and 2](tests.md#1-how-bidcad-is-checked), and [dev-setup.md](../dev-setup.md) to set up a computer.
3. Then by the work:

| Work on | Read |
|---|---|
| The engine | [overview 5 and 6](overview.md#5-inside-a-tab), [protocol.md](../protocol.md), [ADR-0002](../adr/0002-engine-worker-and-offscreen-canvas.md), [ADR-0005](../adr/0005-crash-containment.md), [ADR-0007](../adr/0007-3d-engine.md) |
| The page | [overview 4 to 6](overview.md#4-who-talks-to-whom-and-with-what), [screens and rights](screens-and-rights.md), [states 2](states.md#2-place) |
| The server | [overview 7](overview.md#7-what-holds-the-hard-promises), [data model](data-model.md), then [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) in full. [Storage figures](storage-figures.md) for saving |

**Whoever runs the server**

1. [Operation](operation.md), all of it. It is written to be used in a fault.
2. [Resources](resources.md) and [server-baseline.md](server-baseline.md): what BidCad may use, and what is free.
3. [Process 19](processes.md#19-our-server-restarts): what customers notice of a delivery. [Tests, 7](tests.md#7-by-hand): what to look at before one.
4. [leak.md](../legal/leak.md), before it is needed. Then [ADR-0011](../adr/0011-hosting.md) for the reasons.

**Whoever checks security**

1. [Security](security.md), all of it. Its last part is the list to tick before the opening.
2. [Data model, 3](data-model.md#3-the-walls): the walls in the database. [Screens, 3 and 4](screens-and-rights.md#3-rights): who may do what.
3. [Tests, 5](tests.md#5-runs-that-take-a-defence-out) and [9](tests.md#9-gaps): how a wall is tried, and what nothing checks.
4. [ADR-0009 §9](../adr/0009-web-accounts-sessions-and-ai.md#9-threats) and [ADR-0011](../adr/0011-hosting.md), and then the source, not what its builders say.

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
