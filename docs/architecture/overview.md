# Overview: BidCad, its parts and who talks to whom

State: 2026-12-25. Words as in the [glossary](glossary.md); what signs like R-90 or P15.2b mean stands in the [README](README.md). Every part says whether it is **built** (in `main` and working), **in progress** (on a branch, not in `main`) or **designed** (decided on paper).

BidCad is a drawing program for plans: one draws a floor plan in 2D, makes a 3D model of it, walks through it, and gets prints, pictures and videos. **It is a web page.** The page carries the whole drawing program with it and works on the computer of the person. Our server knows who somebody is, keeps the drawings and passes on what an AI asks for. It never draws.

**Today only the page is built.** It runs without accounts and without a server, opens and saves files on the computer of the person, and keeps a journal in the browser against crashes. The server is an empty frame; its database is written.

## 1. BidCad and what is around it

```mermaid
flowchart LR
  person["Person<br/>with a browser"]
  ai["AI program<br/>of the person"]
  bidcad["BidCad"]
  pay["Payment provider"]
  mail["Mail service"]
  list["Public list of<br/>stolen passwords"]
  watch["Two free<br/>alarm services"]
  card["Page where an AI program<br/>describes itself"]

  person -->|"draws, saves, pays"| bidcad
  ai -->|"works in the open drawing"| bidcad
  person -->|"talks to"| ai
  bidcad -->|"what to charge"| pay
  pay -->|"what was paid"| bidcad
  bidcad -->|"notices"| mail
  bidcad -->|"5 characters of a scrambled password"| list
  bidcad -->|"figures, signs of life"| watch
  bidcad -->|"who is this AI program?"| card
```

| Around BidCad | What it is for | What it gets | State |
|---|---|---|---|
| **Person** | Uses BidCad | Everything that is theirs | Built for one person without account |
| **AI program** | Draws, asks and renders for the person | The one drawing that is open, only after *Allow* | Designed. A connection on one's own computer is built, for development |
| **Payment provider** | Takes the money, keeps the cards | What is bought, name, addresses. We never see a card number | Designed, not chosen |
| **Mail service** | Confirming, recovering, notices. One that costs nothing; we run no mail server of our own | Address and text of the mail | Designed, not chosen |
| **List of stolen passwords** | Refuses a password that is known to thieves | The first 5 characters of a hash, nothing else | Designed |
| **Page where an AI program describes itself** | Says its name and where answers may go, when a person connects it | Only the question. The address is chosen by a stranger, so BidCad asks public addresses only | Designed |
| **Alarm services** | Tell us when BidCad does not answer | Figures, no names | Designed |

There is no AI of ours in this picture, and none is planned (R-61). There is also no copy of the data outside the machine for now (R-95).

## 2. What runs where

This is the rule that shapes everything else (R-90): **the computer of the person does all work in 2D and 3D. Our server never does.** It makes no difference whether the person works by hand or through an AI.

```mermaid
flowchart TB
  subgraph computer["Computer of the person"]
    direction LR
    work["All the work<br/>2D, 3D, renders, videos,<br/>exports, printing"]
    read["Reading files<br/>DXF, PDF, DWG, SVG"]
    pack["Packing what is saved<br/>and unpacking it"]
    small["Small pictures<br/>for the list of drawings"]
  end
  subgraph server["Our server"]
    direction LR
    who["Who is it,<br/>and what may they do"]
    keep["Keeping drawings<br/>and their history"]
    pass["Passing calls of an AI<br/>to the open tab"]
    money["Seats, periods,<br/>orders"]
  end
  computer <-->|"records, versions, calls: small and as bytes"| server
```

| On the computer of the person | On our server |
|---|---|
| Drawing in 2D and 3D, every command, by hand or by an AI | Accounts, places, sessions |
| Renders, videos, exports, printing | Keeping records, versions and files, in order |
| Reading DXF and PDF (built). DWG and SVG in the browser (in progress, P15.14a) | Checking rights, a second time in the database |
| Packing a version before it is sent, and unpacking it (designed) | Passing a call of an AI to the tab, and its answer back |
| The small picture of a drawing for the list (designed) | Seats, orders, periods |
| Keeping finished films and pictures | Mails, the log |

**What the server does with a file:** it counts, checks the sum, stores and hands out the same bytes. In two cases it unpacks or joins bytes: before old steps are removed for good, and when a drawing is passed on. It never knows what is drawn ([ADR-0009 §8.5](../adr/0009-web-accounts-sessions-and-ai.md#85-the-server-does-nothing-in-2d-or-3d-r-90)).

**What follows from this**

- Many people at once cost the server little. How much, P15.13 and P15.23b will measure.
- How fast BidCad is depends on the computer of the person. What was chosen comes out in any case; it may take longer (R-94).
- An AI needs an open tab. With BidCad closed it can do nothing.
- When the server is away, an open tab goes on drawing.

**How it is kept that way:** the server program does not even contain the code. It may use one small crate (a part of our Rust code) for messages and nothing of the engine. The automatic test for this, `server_has_no_engine`, is in progress (P15.2b). In `main` the dependencies are already like that, but the rule of the layers (`xtask/src/layers.rs`) would still allow the engine.

## 3. The parts

```mermaid
flowchart TB
  subgraph tab["Tab of the browser"]
    ui["Page<br/>screens and menus"]
    engine["Engine<br/>in a worker"]
    journal[("Journal<br/>in the browser")]
  end
  ai["AI program"]
  subgraph machine["Machine of the company"]
    proxy["Proxy<br/>certificate, limits"]
    program["Server program"]
    db[("Database")]
    files[("File store")]
  end

  ui <--> engine
  ui --> journal
  ui <-->|"requests and socket"| proxy
  ai -->|"calls"| proxy
  proxy --> program
  program --> db
  program --> files
```

| Part | What it does | Made with | State |
|---|---|---|---|
| **Page** | Screens, menus, panels, command line. Holds a copy of what the engine tells it, and no drawing of its own | React, TypeScript | Built, without accounts |
| **Engine** | Knows the drawing, carries out commands, draws 2D and 3D | Rust, compiled for the browser | Built |
| **Journal** | Every finished command is written down in the browser, so that a crash loses nothing | IndexedDB | Built for one tab. One for each account and drawing, locked: designed (P15.5c) |
| **Proxy** | The door of the machine, for all its products. Holds the certificate and the limits | Exists already | Settings for BidCad: designed ([ADR-0011](../adr/0011-hosting.md), proposed) |
| **Server program** | One process: requests, socket, AI connection, background jobs, and it hands out the page | Rust, Axum | Empty frame; first content in progress (P15.2b) |
| **Database** | Who, what and in which order. Holds the hard promises, see section 7 | PostgreSQL 18 | Tables, walls and guards written, with tests (P15.2a). Nothing uses them yet |
| **File store** | Versions, packed records, placed pictures, as files on the disk | Our own code | In progress (P15.5e) |

BidCad runs as **one** server program on one machine. A second one is prepared in the design but not used ([ADR-0009 §8.3](../adr/0009-web-accounts-sessions-and-ai.md#83-redis-or-not)).

## 4. Who talks to whom, and with what

| From | To | Way | What goes over it | State |
|---|---|---|---|---|
| Page | Engine | Messages between page and worker, types from `crates/protocol` | Commands, mouse, keys; back: what changed (the delta), files | Built: [protocol.md](../protocol.md) |
| Page | Its own computer | Pictures, videos and files the person saves | Finished files | Built |
| Page | Server program | HTTPS requests under `/api/v1` | Login, lists, records, versions in parts, orders | Designed |
| Tab | Server program | The socket `/ws/place`, always open | Who has the pen, "somebody logs in elsewhere", calls of an AI. **No drawing data** | Designed |
| AI program | Server program | HTTPS to `/mcp` | Calls and answers | Designed |
| AI program | Server program | `/oauth/…` | The permission, first given and then renewed | Designed |
| Server program | Database | A network of their own on the machine | Everything that is not a file | Designed |
| Server program | Payment provider | HTTPS | Orders, questions about what was paid | Designed |
| Payment provider | Server program | HTTPS, signed | "Something has changed" | Designed |
| Server program | Mail service | SMTP | Mails out of the outbox | Designed |
| Server program | The page where an AI program describes itself | HTTPS, public addresses only | Its name and its addresses, when somebody connects it | Designed |
| Server program | Public list of stolen passwords | HTTPS | 5 characters of a hash; back a list to compare with | Designed |
| Page | Another program that holds it | The host bridge | Who works, what to open, where to save | Built, for embedding |

A person never talks to the database or the file store. An AI never talks to a tab directly: the server program stands in between and checks each call.

### The way of one step

```mermaid
sequenceDiagram
  actor P as Person
  participant U as Page
  participant E as Engine
  participant J as Journal
  participant S as Server program
  P->>U: click
  U->>E: the mouse, as it is
  E->>E: snap, carry out, draw
  E-->>U: what changed
  U->>J: write it down
  U->>S: send it, within a second
  S-->>U: saved
```

The person clicks. The page passes the click to the engine without understanding it. The engine finds the exact point, carries out the command and draws it. It tells the page what changed. The page writes that down in the journal and sends it to the server. The first five arrows are built; the last two are designed. Details in [processes.md](processes.md#4-working-and-saving).

## 5. Inside a tab

The screen must never wait for work, so the heavy parts run beside it, each in a worker of its own. All of this is built.

```mermaid
flowchart TB
  page["Page<br/>screens and menus"]
  engine["Engine worker<br/>drawings, commands, 2D and 3D view"]
  export["Export worker<br/>DXF, PDF, SVG, PNG"]
  render["Render workers<br/>processor"]
  card["Card worker<br/>graphics card"]
  dark["Darkroom worker<br/>colour of finished pictures"]
  video["Video worker<br/>pictures to a film"]
  pdf["PDF worker<br/>reads plans"]

  page <--> engine
  page --> export
  page --> render
  page --> card
  page --> dark
  page --> video
  page --> pdf
```

| Worker | What it does | When it starts | If it fails |
|---|---|---|---|
| **Engine** | Holds the open drawings and the canvas | With the page | The page starts a new one and brings the drawings back from the journal |
| **Export** | A second copy of the engine that makes the file from a snapshot | With the first export | That export fails; the drawing is untouched |
| **Render** | Several of them trace a picture on the processor | With a render | That render fails |
| **Card** | Does the same on the graphics card, the live view too | With a render, where there is a card | The processor goes on |
| **Darkroom** | Changes the colour of a finished picture without rendering it again | When a colour is changed | That change fails |
| **Video** | Draws or takes each picture of a film and packs them into one file | With a video | That video fails |
| **PDF** | Reads one PDF file | With the first PDF | The sheet is reported, a new worker reads the next one |

Between two workers a file is moved, not copied. The compiled code comes in four pieces, so that nobody loads what they do not use: the engine, the render on the processor, the packing for the card, and the reader of PDF (`xtask/src/wasm.rs`).

Beside all tabs there is one **service worker**. It keeps the files of the page in the browser, so that BidCad opens fast. Today it keeps all of them. Later it may keep the inner parts only as long as the person has the right to them (designed).

**More workers are designed:** one that opens a drawing from the server safely (P15.5d), one that packs versions (P15.5c), one that reads and writes DWG (in progress, P15.14a). Each is alone with its file: what brings it down takes nothing else along.

## 6. The layers of the code

The rule: **a part may only use what stands below it.** So a mistake in a menu cannot reach the geometry, and the engine never knows whether it runs in a browser or in a terminal.

### Rust

```mermaid
flowchart TB
  l6["Layer 6: doors to the outside<br/>wasm, wasm-render, wasm-trace, wasm-pdf, mcp, film"]
  l5["Layer 5: messages and graphics card<br/>protocol, render-gpu, raytrace-gpu"]
  l4["Layer 4: the engine<br/>engine"]
  l3["Layer 3: files, picking, tracing<br/>io, dwg, pdf, pick, raytrace"]
  l2["Layer 2: what is seen<br/>fonts, scene, render, constraints"]
  l1["Layer 1: what a drawing is<br/>color, doc"]
  l0["Layer 0: numbers and forms<br/>geom, mesh, dxf"]
  l6 --> l5 --> l4 --> l3 --> l2 --> l1 --> l0
```

| Layer | Crates (`crates/…`) | What is in it |
|---|---|---|
| 6 | `wasm`, `wasm-render`, `wasm-trace`, `wasm-pdf` | The four pieces for the browser |
| 6 | `mcp`, `film` | Tools for an AI; films without a window |
| 5 | `protocol`, `render-gpu`, `raytrace-gpu` | Messages to the page; the 2D and 3D view; tracing on the card |
| 4 | `engine` | Commands, prompts, selection, snaps, undo |
| 3 | `io`, `dwg`, `pdf`, `pick`, `raytrace` | File formats; finding what is under the mouse; tracing on the processor |
| 2 | `fonts`, `scene`, `render`, `constraints` | Letters; the 3D scene; what is to be drawn; parametric rules |
| 1 | `color`, `doc` | Colours; the drawing itself |
| 0 | `geom`, `mesh`, `dxf` | Geometry; solids; the raw form of DXF |

Not every part of a layer uses every part below it. A few may use a neighbour of the same layer, and those are listed. `cargo xtask layers` checks the rule in the gate; the table is in `xtask/src/layers.rs`.

Two programs stand on top: `apps/cli` (the terminal, built) uses the engine. **`apps/server` stands beside this tower, not on it:**

```mermaid
flowchart LR
  server["apps/server<br/>requests, socket"] --> core["crates/server-core<br/>what the server does"]
  server --> messages["crates/web-protocol<br/>messages to the page"]
  core --> messages
```

`web-protocol` uses no other crate of ours. That is why the engine cannot come into the server through a side door.

### TypeScript

```mermaid
flowchart TB
  web["apps/web<br/>the page as a program of its own"]
  bench["packages/workbench<br/>all screens"]
  client["packages/engine-client<br/>the only door to the workers"]
  kit["packages/ui-kit<br/>buttons, menus, colours"]
  words["packages/i18n<br/>texts"]
  proto["packages/protocol<br/>types made from Rust"]
  api["packages/api-client<br/>the door to the server, designed"]
  web --> bench
  bench --> client
  bench --> kit
  bench --> words
  client --> proto
  bench -.-> api
```

`apps/web` is thin: address, service worker, start. `packages/workbench` holds every screen and can also be put into another program. Only `engine-client` talks to workers. The types in `packages/protocol` are made from Rust and never written by hand. `api-client` does not exist yet (P15.2b begins it).

**One rule for every screen:** a button calls a command of the engine. It never does the work itself. So the menu, the command line, a script and an AI all do exactly the same.

## 7. What holds the hard promises

Each promise is held by one place in the design, mostly the database, because there a forgotten check cannot break it. The rules of the database are written (P15.2a); the server program that works with them is not. The rest is designed.

| Promise | What holds it | Where decided |
|---|---|---|
| An account is open in one place | The database takes only one live session for each account | [ADR-0009 §2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time) |
| Nobody sees what belongs to another | Two walls: the server program, and the database by itself | [§4](../adr/0009-web-accounts-sessions-and-ai.md#4-strict-separation) |
| No work is lost | Journal first, then server; "saved" only when it is on the disk; late work becomes a separate version | [§3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work) |
| Nobody writes too late | The pen, looked at in the moment of writing | [§3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late) |
| Nothing happens twice | One key for each action, stored together with its effect | [§8.2](../adr/0009-web-accounts-sessions-and-ai.md#82-nothing-happens-twice-r-88) |
| An AI works only with the open session | Two locks: permission and activation | [§5.3](../adr/0009-web-accounts-sessions-and-ai.md#53-two-locks) |
| Rights are the same on the screen and in the server | One file, read by both | [§4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78) |
| The server never draws | It does not contain the code | [§8.5](../adr/0009-web-accounts-sessions-and-ai.md#85-the-server-does-nothing-in-2d-or-3d-r-90) |
| A crash of the engine loses nothing | It runs apart from the page; the journal brings the drawing back. **Built** | [ADR-0005](../adr/0005-crash-containment.md) |

## 8. The weak points, said plainly

- **One machine, one disk, no copy outside** (R-95). When it stops, nobody can log in; open tabs draw on. When its disk dies, everything of everybody is lost. A copy of the database is to be made there each day (designed); it helps against a mistake of ours, not against a dead disk.
- **The machine is shared** with other products. BidCad gets a fixed share of it. What is free there was measured once: [server-baseline.md](server-baseline.md).
- **An AI needs an open tab that is awake.** On a telephone, or in a tab hidden for long, it will often get no answer.
- **The password is the only lock** at login. There is no second code (R-83). A thief whom nobody notices for 24 hours is treated like the owner.
- **The computer on which BidCad is built decides what runs.** Nothing shows yet that a build is the right one, only that it was not changed on the way.
- **What is not protected at all** is listed in [security, 9](security.md#9-what-is-not-protected).
- **We run our own sign-in for AI programs.** It is small and follows the standard, and it is looked at twice before the opening.
