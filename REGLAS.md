# REGLAS — Owner Rules

> These are the project owner's rules. They are obeyed **literally**, by the orchestrator and by every agent, and they **override** `plan.md`, skills, agent definitions and any default behaviour. The owner writes in Spanish; every rule is recorded here in English. Rules are never deleted — only superseded explicitly by the owner (mark the old rule `SUPERSEDED by R-xx`).
>
> Format: `R-<nn>` · date recorded · rule.

## 1. Product and scope

- **R-01** · 2026-10-22 · BidCad is a complete replacement for industry-standard desktop CAD, delivered as a **complete, functional, real web application**. Not a demo, not a prototype, not a mock.
- **R-02** · 2026-10-22 · BidCad is built from the source repository at `/media/dikay/Disco F/cadcraft`, converted to a full web format, inside `/media/dikay/Disco F/BidCad`.
- **R-03** · 2026-10-22 · **No credits to the source project's authors or any third party** in the product: no names, logos, links, About-window credits, contributor lists, brand assets or marketing mentions. — the earlier note about keeping licence texts is SUPERSEDED by R-25 (2026-10-22).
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

## 9. Credits, licences, commits and references (recorded 2026-10-22 07:52)

- **R-25** · 2026-10-22 · **No third-party credits and no third-party licence notices of any kind** — not in the UI, README, markdown files, code headers, `LICENSES/` folders or anywhere else. BidCad is the owner's own product: it is built by looking at the reference and creating something better; the owner does not want the reference's licence or credits brought into the repository. (Supersedes the licence note of R-03.) SUPERSEDED in part by R-74 (2026-12-24): one small place with the licences of libraries.
- **R-26** · 2026-10-22 · **No AI credits anywhere**: no `Co-Authored-By` lines, no "generated with" footers, no mentions of AI tools or vendors (Claude, Anthropic, OpenAI, opencode, …) in commits, markdown files, code or anything else.
- **R-27** · 2026-10-22 · `.claude/` and the rest of the agent tooling **are committed with the repository**. The repository is **fully private**.
- **R-28** · 2026-10-22 · Commit **titles and descriptions short and clear**; descriptions include the **date and time**.
- **R-29** · 2026-10-22 · **No references to AutoCAD** (or similar products) in the code, in credits or in anything else unless the owner says so.

## 10. Repository, licence, testing and hosting (recorded 2026-10-22 07:48 -05)

- **R-30** · 2026-10-22 · The product is **tested locally first** (localhost). No hosting of any kind yet. SUPERSEDED in part by R-62 (2026-12-24): BidCad will be hosted; it is still tested locally first.
- **R-31** · 2026-10-22 · BidCad's licence is **private/proprietary and strong**: the code is the owner's own product; nobody who has it now or in the future (including collaborators) may sell it, redistribute it or commercialize it. Implemented by the root `LICENSE` (BidCad Proprietary License).
- **R-32** · 2026-10-22 · The git identity is the owner's (`ldikay99`, already logged in); the remote is a **private** GitHub repository under that account.

## 11. Integration target (recorded 2026-10-22)

- **R-33** · 2026-10-22 · **No login, no account creation, no user/organization management** in BidCad. SUPERSEDED by R-66 (2026-12-24).
- **R-34** · 2026-10-22 · BidCad is built as a separate project so it can later be **integrated into the owner's existing product BidFlow** (`Bizzgrowth/bidflow`) without complications. Design for that compatibility; do not modify work already in progress because of this.

## 12. Machine usability (recorded 2026-10-22 08:12)

- **R-35** · 2026-10-22 · BidCad work must **never take over the owner's machine**: the owner must always be able to use the PC while agents build and test.

## 13. Product name and responsive layout (recorded 2026-11-03)

- **R-36** · 2026-11-03 · The owner's product formerly called BidFlow is now named **BidStimate** (renamed 2026-11-02). Every mention of the integration target (R-34, D-14) means BidStimate; the GitHub repository is still `Bizzgrowth/bidflow`. BidCad does not modify BidStimate.
- **R-37** · 2026-11-03 · The platform must be **left perfectly finished**, and that includes a **responsive** layout: BidCad must work properly on every screen size (phone, tablet, laptop, large desktop) and with touch input. Remaining errors found by QA are fixed before new feature phases.

## 14. Product vision and friendliness (recorded 2026-11-04)

- **R-38** · 2026-11-04 · **Product vision:** BidCad is Bizzgrowth's own CAD — **more advanced, friendlier and more powerful** than industry-standard desktop CAD (which is very manual and command-heavy), **operable by an AI**, and **fully customizable** by the person using it. It will be **sold as licences or memberships**: design every feature so it can be gated, measured and supported commercially.
- **R-39** · 2026-11-04 · **Anything that looks interactive must be interactive.** Every colour swatch opens a colour picker (index colours, true colour, ByLayer/ByBlock, recent colours, eyedropper where the platform allows) and applies the change through engine commands; no control may look clickable and do nothing. Prefer direct manipulation and visible controls over typing commands, while keeping the command line for experts.
- **R-40** · 2026-11-04 · **Everything is custom-styled with BidCad's own palette; nothing native.** No browser/OS default controls or colours: no native `<select>`/`<datalist>` dropdowns, native menus, native `title` tooltips, native colour/date/number pickers or default scrollbars, and no system accent colour or `color-scheme` default bleeding into the UI. Every dropdown, menu, tooltip, scrollbar, focus ring and form control is BidCad's own component themed with its tokens (dark and light).
- **R-41** · 2026-11-04 · **Everything fits the field of view.** Menus, popovers, tooltips, dropdowns, dialogs and panels always stay inside the visible viewport (flip/clamp/scroll inside), on every screen size.
- **R-42** · 2026-11-04 · **Performance is top priority.** Every change keeps or improves interaction latency, frame rate, load time and memory; performance budgets are enforced, and a regression is a defect.

---

## 15. Product language (recorded 2026-11-04)

- **R-43** · 2026-11-04 · **BidCad is an English product for a foreign market.** Everything the user or an AI sees is English: UI, commands, prompts, messages, errors, API/MCP/CLI responses, sample drawings, templates, docs for users, validations and tests. The interface opens in English whatever the browser language. Translations are integrated later as optional languages; until then no task spends time on them and no check requires a non-English catalog to be complete. Existing Spanish-named identifiers in code are left as they are (renaming them is not worth the churn); new code is English. Conversations with the owner stay in Spanish.

## 16. Autonomous work and the 3D engine (recorded 2026-12-22)

- **R-44** · 2026-12-22 · **HARD RULE: agents working in parallel never run complete suites.** Each agent runs only the unit tests and the tests affected by what it is touching. **Only the orchestrator runs the final suite.** (Reinforces R-16 and R-17.)
- **R-45** · 2026-12-22 · **BidCad integrates the whole 3D engine**: absolutely everything needed to go from a floor plan to its 3D render, so that exporting to Blender is faster and any AI can create the whole 3D model easily. It must be full and complete, and whatever BidCad is missing is fixed.
- **R-46** · 2026-12-22 · **Renders of images and videos are fast on any computer.** Any graphics card is used, whatever its maker or model: full focus on AMD and NVIDIA, AMD first, and the processor when there is no card. Users with a small card or without one count too. The goal is good quality in much less time than Blender, for making pictures and videos and for viewing them. Any language or technique may be used to get there.
- **R-47** · 2026-12-22 · **Videos are exported at 24, 30 or 60 frames per second as the user chooses; the default is 30 fps at 1080p.** Exporting must be fast, also with few resources.
- **R-48** · 2026-12-22 · **The 3D view has three or four viewing modes like Blender's**, from the lightest to the most realistic, so that each user picks how much the computer works.
- **R-49** · 2026-12-22 · **Rendering is fast for the resolution and quality the person chooses, with or without a graphics card.** (Clarifies R-46: beating Blender is not the requirement; being fast in both cases is.)
- **R-50** · 2026-12-22 · **The plan and the 3D view can be shown side by side** (split screen), and one can enter and leave it. It must not fail.
- **R-51** · 2026-12-22 · **Levels are done properly for buildings of several floors, so that an AI or the person can decide and correct them**, because the recognition may fail and failures are not wanted: in construction nothing can fail.
- **R-52** · 2026-12-23 · **One makes the plans, the renders and one's own animations inside BidCad, and they are kept in the same project**: a cinematic camera with keyframes that are added and moved, animation curves for the camera and a player for them right there, and everything exports.
- **R-53** · 2026-12-23 · **Every side panel and side bar can be closed or hidden and brought back.** A laptop has little room, and this must always be taken into account.
- **R-54** · 2026-12-23 · **Moving in the 3D view and in walk mode is easy**, and one sees where the cameras are, those an AI placed and those a person placed or adjusts.
- **R-55** · 2026-12-23 · **Agents work faster and consume less**, without getting in the way of anything.
- **R-56** · 2026-12-23 · **Shaders like Blender's, but faster here**: they give life to things. The person can adjust them and so can an AI, with enough detail to make videos and pictures of the level of those made with generative AI.
- **R-57** · 2026-12-23 · **Very detailed plans and models run smoothly**, in the plan (many lines), in the 3D view and in the render. Times Square is the example that quality, detail, performance and objects are measured with.
- **R-58** · 2026-12-23 · **The way of the camera is seen as a line in the 3D space**, it can be shown and hidden, and the line itself can be moved.
- **R-59** · 2026-12-23 · **Doors, windows and other objects can be used**: one opens and closes doors, windows and other interactive objects. Each knows how it opens and closes, also double doors, double windows, display cabinets and closets.
- **R-60** · 2026-12-23 · **BidCad itself turns PDF plans into plans that can be edited**, and from them 3D and renders. On import, all the sheets are shown side by side in a horizontal viewer and the person chooses which ones to convert; only those are converted, so that descriptions and other texts are not redrawn as lines.
- **R-61** · 2026-12-24 · **There is no AI inside the project and none is given away.** Everyone uses the AI they already have, and it works with BidCad through MCP. (original: "nosotros no vamos a poner ia en el proyecto, no vamos a regalar ia, … cada quien usa la ia que tenga y la usa via mcp")
- **R-62** · 2026-12-24 · **BidCad is hosted and paid per person; no executable and no installer.** The membership is of one user, paid monthly, quarterly or yearly. There are two ways: a single person, or a company that buys the places of its people; both get the same product, there are no Pro or Ultra levels, no weekly usage and no free plan. (original: "lo vamos a hostear, y cobraremos licencia por persona"; "aquí no me vas a poner que si pro, ultra")
- **R-63** · 2026-12-24 · **An account is logged in at one place only.** Logging in somewhere else, also in another browser of the same computer, logs out the place before, so an account can never be used by several people at once. (original: "solo puedes estar en un sitio")
- **R-64** · 2026-12-24 · **Nobody can see or edit what belongs to another**: strict separation of customers, also through MCP, and nothing is exposed that must not be. (original: "evitar que alguien edite lo de otro o vea lo de otros, toca tener esto bien blindado")
- **R-65** · 2026-12-24 · **All formats of plans are supported**, saved without losses. The manual (in `docs/`) and the README are kept up to date like a product.
- **R-66** · 2026-12-24 · **The accounts live in BidCad**, for single persons and for companies.
- **R-67** · 2026-12-24 · **Whoever logs in while the account is open elsewhere is told so and must confirm**; confirming logs out the other place, and without confirming nobody gets in. No one-time codes for now: codes and authenticator apps come later, once the most important things are built and firm. (original: "debería decirte que ya hay alguien logueado y se cerrará la sesión, si la persona confirma, se desloguea al otro")
- **R-68** · 2026-12-24 · **Being logged out never loses work**: everything is saved. (original: "todo queda guardado, nada se pierde, eso quiero que lo manejes muy bien")
- **R-69** · 2026-12-24 · **A connection of an AI cannot be shared around the membership**: it works only with the session that is open, one per account, and stops when that session closes. It must be easy to connect and very secure.
- **R-70** · 2026-12-24 · **The drawings of a company belong to the company.** When a person leaves, the place is taken back and given to another, and the drawings stay.
- **R-71** · 2026-12-24 · **Prices, in US dollars whatever the country, per person: 249 a month, 690 a quarter, 2,490 a year.** The place of a company costs the same. No offer for first customers. BidCad is not sold as a cheap program: it takes the place of the ones for plans, 3D, render and video together.
- **R-72** · 2026-12-24 · **Connecting an AI must be easy to understand for somebody who is not technical**: copy an address, paste it in the AI, log in, allow. No technical words on those screens.
- **R-73** · 2026-12-24 · **No page of licence notices in BidCad; BidCad is not open source.** R-25 stands without exception. Consequence: a library whose licence asks for a notice when it is handed out is not sent to browsers, so DWG files are opened by the server. (original: "no, BidCad no es de código libre") SUPERSEDED by R-74 (2026-12-24).
- **R-74** · 2026-12-24 · **The licences of the libraries are mentioned in the small places nobody runs into**, to avoid legal trouble. Nowhere else: not on the main screens, plans, prints, PDFs, pictures or videos. BidCad itself stays closed and the owner's own product. (original: "las ponemos en las partes chicas, las que nadie ve, para tener la mención y evitar problemas")
- **R-75** · 2026-12-24 · **No refunds**: the month, the quarter or the year that was paid is used up to its end. This is said clearly before paying and in the terms.
- **R-76** · 2026-12-24 · **In a company, the owner sees the drawings of all their people; everybody else sees only their own.** Nothing is mixed: changing something in the address of the page never shows what belongs to a colleague, another company or another person. The owner sees nothing of anybody outside the company.
- **R-77** · 2026-12-24 · **Without a place, BidCad does not work**, also for the owner of a company: the account and the people can be there, but nothing is shown and nothing can be used until a place is bought and assigned. SUPERSEDED for the owner of a company by R-80 (2026-12-24).
- **R-78** · 2026-12-24 · **Roles, permissions and what each one sees are the same in the interface and in the server**, from one source, so that they never disagree.
- **R-79** · 2026-12-24 · **A company cannot switch off the AI of its people**: it is a main part of BidCad.
- **R-80** · 2026-12-24 · **The owner of a company without a place only looks at the drawings of their people; with a place they also edit them.** Whoever is invited and has no place sees only the menu of the page: no drawings, no 2D, no 3D, nothing of the inside. Roles, permissions and views of the interface are built for this.
- **R-81** · 2026-12-24 · **Whoever stops paying can open and download what is theirs, and nothing else**: no editing or changing of any kind, no exporting, no rendering.
- **R-82** · 2026-12-24 · **After 12 hours without activity the account is logged out by itself, and everything is saved, also what the person did not save.** Every change is in the history, and the history is large, so that work can really be recovered. *Clarified by the owner the same day:* the last 1,000 steps of each drawing one by one, and before them a version every 200 steps that is never deleted (`docs/architecture/resources.md`).
- **R-83** · 2026-12-24 · **No codes and no confirmations by mail when logging in.** If a second factor ever comes, it must cost nothing and be complete; nothing is paid for sending. (R-67 stands.)
- **R-84** · 2026-12-24 · **An account may create and open as many drawings as the person wants**; what is limited is the place where the account is used, never the number of drawings.
- **R-85** · 2026-12-24 · **When a person leaves a company, their drawings can be given to another person in the same step in which the place changes hands.**
- **R-86** · 2026-12-24 · **Security details are decided by the orchestrator as the expert**; the owner is asked only about the business, in plain words.
- **R-87** · 2026-12-24 · **No rate limit on MCP**: AIs work very fast and limiting them would kill the product. Rate limits belong in other places (logging in, recovering a password, signing up). (original: "aquí meter rate limit en mcp no tiene sentido, en absoluto")
- **R-88** · 2026-12-24 · **Nothing happens twice**: a double click, a repeated request or a repeated event never charges twice, never fails to charge, never creates or deletes anything twice.
- **R-89** · 2026-12-24 · **The architecture is documented in `docs/` the way a whole software company would do it**: complete architecture, complete flow diagram, process diagrams and the rest that each trade needs, not only the architect's view.
- **R-90** · 2026-12-24 · **The computer of the person provides the resources for everything in 2D and 3D**, whether they work on the web by hand or through MCP: drawing, 3D, renders, videos and exports. Our server never does that work. A hundred people at once must not bring it down.
- **R-91** · 2026-12-24 · **BidCad is hosted on the company's own server** (4 cores, 16 GB, shared with its other products). The other servers in the owner's SSH configuration belong to other projects and are not used.
- **R-92** · 2026-12-24 · **Everything is written down in the project, not in the memory of an AI**: rules, decisions, plans and what is left. Whoever opens another session must find it all here.
- **R-93** · 2026-12-24 (said 2026-12-22) · Work for the owner to look at is left as local files in their downloads folder, never as pages on another service; progress messages carry the real clock time.
- **R-94** · 2026-12-24 · **What the person chose is what they get**: BidCad never lowers a format, size, quality or frame rate by itself because the computer is weak. If they chose a format, they wait for that format. (original: "si eligió un formato, espera ese formato")
- **R-95** · 2026-12-24 · **No backup copy outside our server for now: planned, not done**, so that no time goes into it. (original: "no haremos copia de seguridad por fuera, no ahora, planeado pero no hecho")
- **R-96** · 2026-12-25 · **The storage of files on the server is our own, made better so that it does what BidCad needs, with no vulnerabilities.** Approved instead of a library that brings in an unmaintained one. (original: "bien, hazla nuestra y mejorala para que funcione para lo que necesitamos, nada de vulnerabilidades por favor")
- **R-97** · 2026-12-25 · **Not a dollar more than needed.** Services are free or our own. Mail goes through what costs nothing. No domain is bought for now: until the owner has one, BidCad gets a name like the company's other products on that server. (original: "si lo encuentras en masivos y gratis o lo creas, adelante, no vamos a pagar de más ni un dólar"; "no te preocupes por el dominio aún")
- **R-98** · 2026-12-25 · **Nobody from outside is paid for security or for legal texts: we do both ourselves.** The security review before opening is ours, and terms, privacy and the rest are written by us from what we know of BidCad and the company. An outside review or a lawyer is not proposed again. (original: "no entendí por qué pagaría por alguien de afuera cuando te tengo a ti")
- **R-99** · 2026-12-25 · **Unknown vulnerabilities are to be known or discovered; that they are unknown is no excuse.** Each part is attacked to the limit, with every kind of attack that can be imagined, known or not. (original: "no me sirve que me des excusas de las desconocidas, precisamente las tienen que conocer o descubrir, no mas excusas como esas")
- **R-100** · 2026-12-25 · **The web, its addresses and the MCP connection are the most sensitive parts: attacks and corrections begin there**, before drawings and files. (original: "claramente la web y el mcp es lo mas sensible, la url y demas")

## Derived operating rules (from the above, binding)

- **D-01** (from R-13) · The model table in `plan.md` §8.1 is binding; a task harder than its class is re-dispatched to a stronger model, never silently continued.
- **D-02** (from R-15/R-16) · Each parallel agent works in its own git worktree with a private `CARGO_TARGET_DIR` on the Linux filesystem and deletes it when done; Docker resources carry the label `com.bidcad.project=bidcad` and only labelled resources are ever pruned.
- **D-03** (from R-17/R-18) · Only the orchestrator runs `scripts/gate.sh`, commits to `main`, pushes, and edits `BITACORA.md`, `TAREAS.md` and `REGLAS.md`.
- **D-04** (from R-03, R-25, R-26, R-29) · `cargo xtask branding` must report zero findings on product surfaces (plan.md §2.5).
- **D-05** (from R-06) · Any non-English text found in the repository (outside i18n catalogs for non-English locales) is a defect.
- **D-06** (from R-21) · Owner-facing messages: only the final checkpoint. Owner decisions still pending are resolved with documented defaults (plan.md §11) instead of stopping; the final checkpoint lists them.
- **D-07** (from R-22) · `docker/compose.yaml` contains **services only** (PostgreSQL, dev mail catcher). BidCad's web app, server and CLI run natively on the host. Production images (P12.4) are deferred until the owner asks.
- **D-08** (from R-23) · BidCad port block (verified free on 2026-10-22; other projects occupy 3000, 4000, 5199, 5433–5441, 6380, 8080–8099, 54321–58080): web dev **47310**, web preview/E2E **47311**, API server **47320**, PostgreSQL (container 5432) **47332**, dev SMTP **47325**, dev mail UI **47326**, CSP test server **47313**; agents' parallel Playwright runs use **47314–47319**. All bound to `127.0.0.1`. Scripts check the port is free before starting and fail clearly otherwise.
- **D-09** (from R-23, R-35) · Other projects run on this machine: at most **2 build-heavy** specialist agents in parallel (doc-only agents do not count). Every build/test command runs as `nice -n 19 ionice -c3 …` with `CARGO_BUILD_JOBS=2`, nextest `--test-threads 2`, Vitest `--maxWorkers 2`, Playwright `--workers 1` and one browser at a time. Whole-workspace test runs only once at the end of a task; iterate per crate/package. The orchestrator keeps a priority governor running that renices BidCad build/test processes to the lowest CPU/IO priority.
- **D-10** (from R-26, R-28) · Commit message format: `<type>(<scope>): <short title>` + blank line + one or two short lines + `YYYY-MM-DD HH:MM TZ`. Agent branches are squash-merged by the orchestrator with a message in this format, so agent commit messages never reach `main`.
- **D-11** (from R-29) · Drafting conventions are described neutrally ("desktop drafting convention", "industry-standard behaviour"). File-format byte sentinels that literally contain a product name are stored as byte arrays without the readable word.
- **D-12** (from R-31) · Every package manifest declares the proprietary licence (`license = "LicenseRef-BidCad-Proprietary"` with `license-file = "LICENSE"` where applicable in Cargo; `"license": "UNLICENSED"`, `"private": true` in npm). Nothing is ever published to crates.io or npm.
- **D-13** (from R-32) · Remote `origin` = `https://github.com/ldikay99/BidCad` (private). The orchestrator pushes `main` after every green gate.
- **D-14** (from R-33, R-34) · Identity, tenancy and permissions come from the host (BidFlow) at integration time. Until then BidCad runs as a single local workspace with no auth. The server exposes a clean, documented API with a pluggable "host context" (trusted headers/tokens issued by the host) instead of its own accounts. The web UI is packaged so it can be embedded (a mountable workbench component/package plus a postMessage/host bridge), with files coming from and returning to the host. SUPERSEDED by R-66 (2026-12-24): BidCad has its own accounts, companies and memberships (ADR-0009).
- **D-15** (from R-15, R-35) · Disk discipline: the root filesystem is small (≈ 45 GB free at start). Rust builds use `debug = 0` for dev/test profiles and `CARGO_INCREMENTAL=0`; each crate compiles its integration tests into **one** test binary (`tests/all/main.rs`); a private target dir must stay under 10 GB; check `df -h ~` before full builds and stop when free space < 8 GB.
- **D-16** (from R-35, owner approval 2026-10-22: "make it faster if recommended, as long as it does not affect the remote") · Build artefacts live on the Linux filesystem, not on the NTFS data disk: Rust targets in `$HOME/.cache/bidcad/targets/*`; JavaScript packages through pnpm's global virtual store (`enableGlobalVirtualStore: true` in `pnpm-workspace.yaml`, store at `~/.local/share/pnpm/store`), so each checkout's `node_modules` holds only links. Vite/Vitest configs allow the store directory (`server.fs.allow`). Nothing about the remote changes.

- **D-17** (from R-21, R-35, R-42, owner 2026-11-04: "you know which decisions to take to speed things up") · Gate speed: the gate's E2E stage runs **Chromium only** by default; the **three-browser run** (`scripts/gate.sh --browsers all`) is required at least once a day of active work, before closing any phase, before a release, and whenever a change targets browser-specific behaviour (touch, WebKit, Firefox). fmt/clippy/nextest are skipped automatically when no Rust input (`crates`, `xtask`, Cargo files, toolchain) changed since the last green gate (recorded in `~/.cache/bidcad/gate-last-green`); `--full` forces them. Several independent agent branches are merged and then gated together; a red gate is bisected by reverting the newest merge first. Gates start when the 5-minute load average is below about 10–12 (bounded wait). All translation work (other languages, localized command line, catalog migration) is paused until the end of the project.
- **D-18** · 2026-12-25 · (from R-35, R-55 and the owner's words of today: their browser must stay quick while the agents test, and nothing of ours may stay behind) Heavy work runs only through `heavy`, which puts it in a box of the system behind the owner's programs and closes everything the command leaves, browsers too. Repeated tests that force writes run in memory; the real disk gets one round at the end. A browser is opened only for what needs one: drawing, pointer, real layout, the browser's own storage.
