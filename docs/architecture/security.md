# Security: what is protected, from whom, and what is not

State: 2026-12-25. Words as in the [glossary](glossary.md). Decisions are in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) and [ADR-0011](../adr/0011-hosting.md). This document decides nothing: it shows which wall holds what, how each one is proved, and what no wall holds.

**Nobody works with accounts yet.** So most of what follows protects something that is still being built. Each part says how far it is:

| Mark | What it covers here |
|---|---|
| **Built** | The page with its engine and its readers of files. The database with its walls and guards, tested by itself; it comes into `main` together with this folder, and no program that a person uses works with it yet. The list of what an AI may start, not used yet |
| **In progress** | The server program (P15.2b) and the file store (P15.5e). Their tests exist on their branches |
| **Designed** | Everything else: logging in, one place, saving, the connection of an AI, paying, the machine |

Sections: [the five promises](#1-the-five-promises) · [what and from whom](#2-what-is-worth-protecting-and-who-might-attack) · [borders](#3-the-borders) · [walls](#4-the-walls) · [one request](#5-the-chain-of-one-request) · [page and AI](#6-the-page-and-the-ai) · [files](#7-files) · [secrets](#8-secrets-sessions-keys) · [**not protected**](#9-what-is-not-protected) · [how it stays safe](#10-how-it-stays-safe)

## 1. The five promises

1. **Nobody sees the drawings of another company.** Two independent parts check it at every request: our program, and the database by itself. If one forgets, the other still says no. Inside a company it is the same: a person sees their own drawings, the owner sees all, an administrator sees none of others.
2. **An account works in one place.** The database accepts only one open login for each account. Whoever logs in elsewhere is asked first, and then the place before is closed. A copied cookie alone opens nothing.
3. **An AI does only what its person may, and less.** The person lets it in, and says *Go on* again after each login. It reaches the one drawing that is open. It cannot open another one, read a file, delete or share. The state before its first change is kept.
4. **Nothing paid gets lost, and nothing unpaid works.** Our own order is written before anybody pays. When the payment provider reports something, we ask it whether that is true. Once a day we compare everything. The database itself refuses to call something paid without a paid order.
5. **What the person drew does not get lost.** It is first written down in the browser, then sent. "Saved" is said only when it is on the disk of our server. Work that comes too late becomes a version of its own.

**What limits these promises stands in [section 9](#9-what-is-not-protected).** The two largest limits: there is no copy outside our one server, and whoever has somebody's password is in until somebody notices.

## 2. What is worth protecting, and who might attack

### What is worth protecting

| What | Why it matters |
|---|---|
| **Drawings and their history** | Unpublished plans of buildings, with names and addresses of clients. The reason for everything else |
| **Accounts** | Mail address and password open the drawings |
| **Who belongs to a company, with which role and seat** | Decides who sees what |
| **Payments and orders** | Money, and the right to work. We never have a card number |
| **The live session and the AI connection** | Whoever holds them is that person for a while |
| **The log and what people agreed to** | Proof. It is worth something only if nobody can change it |
| **Our secrets, and the way in which a new build gets to the server** | Whoever has these needs nothing else |
| **That BidCad answers at all** | Many people work with it at the same time |

### Who might attack

| Who | What they have | What they try | Held by |
|---|---|---|---|
| **A stranger** | The internet | Guess passwords, flood us, trick a customer's browser with a page of their own | Counters, limits, the check of where a request comes from |
| **A customer against another customer** | An account, a changed page, much time | Ask for what belongs to somebody else | Two walls ([5](#5-the-chain-of-one-request)) |
| **A colleague or administrator** | A seat in the same company | See more than their role allows, by a detour over seats or invitations | The same two walls, by holder and role |
| **Somebody who was sent away** | An open tab, an AI, work without network | Go on reading, or write something at the last moment | One step ends membership, session, AI and pen together |
| **A thief of a session or password** | A cookie, a browser profile, a password | Be that person | Place key, new browsers are slow, *It was not me* |
| **Who made a hostile file** | A drawing, a PDF or a picture that somebody opens | Stop the page, run something, reach other data | Readers with limits, in a worker of their own; the server opens no file |
| **Who deceives the AI** | Text inside a drawing that gives it orders | Have the AI do what its person never asked for | The AI can reach only little ([6](#what-an-ai-may-start)) |
| **Who pretends to be the payment provider** | The public address for its messages | Be shown as paid without paying | The message is only a hint; we ask the provider |
| **Another product on the machine** | A container next to ours that was taken over | Reach our database or files | Networks, users and a firewall of our own |
| **We ourselves** | Every right | Nothing. A mistake: a forgotten check, a wrong command, a bad delivery | The second wall, tests that take a defence out, the test system, the daily copy |

## 3. The borders

A border is a place where something arrives that must not be believed. The numbers in the diagram are those of the table.

```mermaid
flowchart TB
  file["Any file<br/>drawing, PDF, picture, font"]
  subgraph computer["Computer of the person: not believed by us"]
    page["Page and engine"]
  end
  ai["AI program<br/>of the person"]
  subgraph machine["Our machine, shared with other products"]
    proxy["Proxy<br/>of all products"]
    server["Server program"]
    db["Database"]
    disk["Files on the disk"]
    others["Other products"]
  end
  services["Services outside<br/>payment, mail"]
  build["Computer on which<br/>BidCad is built"]
  file -->|"1"| page
  page -->|"2"| proxy
  ai -->|"2"| proxy
  proxy -->|"3"| server
  server -->|"4"| db
  server -->|"5"| disk
  server -->|"6 call of an AI"| page
  services -->|"7"| server
  others -->|"8"| server
  build -->|"9"| server
```

| | Border | What is checked there | State |
|---|---|---|---|
| **1** | A file reaches the page | Its size, its numbers, how deep and how often things repeat. It is read in a worker, never as a program | Built |
| **2** | The internet reaches our machine | Encryption, and how many requests come at once. For people at most half of them from one address. **The proxy decides nothing about rights** | Designed |
| **3** | A request reaches the server program | The visitor's address, only from the proxy itself. The name asked for, and the page it comes from. Size. Then who it is, their role, and the drawing. Of an AI: its key, the *Go on* of this session, the list of the allowed | In progress; login, place and AI designed |
| **4** | The program reaches the database | Row security asks again who may see what. The guards ask what a row may become | Built |
| **5** | The program reaches the files | Names are two numbers made by the server. Size and sum must be right. Nothing is written over | In progress |
| **6** | A call of an AI reaches the open tab | The tab looks at the same list a second time, and at the right of the person | List built, the rest designed |
| **7** | A service outside speaks to us | The signature over the bytes as they came, and then we ask the provider ourselves | Designed |
| **8** | A neighbour on the machine | No way into our networks and folders. The database has no port on the machine | Designed |
| **9** | A new build arrives | A key that can only deliver, the sum of the file, the full gate before, the test system first, a check that changes nothing. **Not checked yet:** whether the build was right when it left ([section 9](#it-rests-on-others-or-on-the-one-machine)) | Designed |

**The other direction counts too.** The server program calls the payment provider, the mail service, the public list of stolen passwords, and the address where an AI program describes itself. That last address is chosen by a stranger. So the program connects only to public addresses, and the firewall refuses the inner ones as a second wall ([ADR-0009 §5.2](../adr/0009-web-accounts-sessions-and-ai.md#52-signing-in), [ADR-0011 §3.3](../adr/0011-hosting.md#33-the-wall-towards-the-neighbours); designed).

Everything on the computer of a person is under the control of that person. The page hides what is not allowed so that nobody is annoyed. **It protects nothing.** What counts is asked again behind border 3.

## 4. The walls

**How to read "Test that proves it".** Only tests that exist today are named. Those of the database are in [`crates/server-core/tests/sql`](../../crates/server-core/tests/sql). A test marked "branch" is on the branch of its task. **"None yet"** means that the wall is on paper; the test it must have is named in [ADR-0009 §9.5](../adr/0009-web-accounts-sessions-and-ai.md#95-the-findings-of-the-two-security-reviews-one-by-one) or in the section that is linked.

| Threat | Wall | Where | Test that proves it | State |
|---|---|---|---|---|
| **A customer against another** | | | | |
| Reading or changing what another company owns | Row security by workspace | `0006_walls.sql` | `the_wall_between_workspaces_holds_alone`, `an_id_of_somebody_else_does_nothing`, `companies_are_apart_too` | Built |
| Reading the drawing of a colleague | Row security by holder and owner | `0006_walls.sql` | `wall_inside_company`, `only_who_may_edit_changes_a_drawing` | Built |
| Seeing the past of a drawing that was passed on | The new holder's view begins at a number | `0006_walls.sql` | `receiver_sees_no_past` | Built |
| A route that forgets to ask | One way to a workspace and to a drawing; the server program asks before the database does | `tenant.rs`, `guard.rs` | Branch: `nobody_reaches_what_belongs_to_another`, `the_server_holds_when_the_database_does_not` | In progress |
| A new route that nobody thought about | Every operation needs a line of rights and a row in the isolation test | `permissions.json`, `tests/isolation` | Branch: `every_operation_has_a_case`, `a_forgotten_row_is_seen`, `a_way_past_the_rules_is_seen` | In progress |
| A mistake in a query reaches passwords, or writes into a drawing | Two small roles; content is written only by functions of the database | `setup/roles.sql`, `0006_walls.sql` | `the_roles_of_the_server_are_small`, `the_roles_have_no_other_way`, `content_is_written_by_functions_only`, `functions_are_closed_by_default` | Built |
| **Somebody who was sent away** | | | | |
| Reading on after leaving | Membership and session are looked at in every question | `0005_frame_rules.sql` | `who_left_reads_nothing`, `a_closed_place_reads_nothing` | Built |
| Writing at the last moment | Whatever takes the right away closes the pen in the same step | `0005_frame_rules.sql` | `losing_the_right_closes_the_pen`, `a_pen_never_outlives_its_right`, `a_goodbye_meets_the_work_of_that_person` | Built |
| Coming back by an old invitation | Invitations end with the goodbye | `0007_guard_rules.sql` | `a_goodbye_ends_every_invitation`, `joining_needs_an_invitation` | Built |
| The open tab, the local copies | The tab is told, and the key of that workspace is gone | [§3.5](../adr/0009-web-accounts-sessions-and-ai.md#35-what-stays-on-a-shared-computer) | None yet | Designed |
| **A stolen session or password** | | | | |
| One account in two places | A unique index: one live session | `0001_accounts.sql` | `ten_logins_one_live`, `two_live_sessions_are_impossible` | Built |
| Something stays open after the end | One function ends a session with everything that hangs on it | `end_session()` | `an_end_takes_everything_pending`, `an_end_for_safety_leaves_no_seconds`, `nothing_is_allowed_in_an_ended_session` | Built |
| A copied cookie | Place key, proof, place pass | [§2.1](../adr/0009-web-accounts-sessions-and-ai.md#21-what-ties-a-session-to-one-computer) | None yet | Designed |
| Guessing passwords | Length, list of stolen ones, a slow hash, counters. No account is ever locked | [§1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) | `secrets_are_never_stored_plain` (only that the table takes nothing but such a hash); the rest none yet | Designed |
| A thief who knows the password | A notice, new browsers are slow and may not change the account, *It was not me* | [§1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) | None yet | Designed |
| **A stranger** | | | | |
| A page of somebody else presses our buttons | Exact name and exact origin, never "the same site" | `door.rs` | Branch: `foreign_origin_is_403`, `the_neighbour_on_the_same_parent_name_is_a_stranger`, `a_socket_needs_our_origin`, `foreign_host_is_refused` | In progress |
| Pretending another address | Only the entry of the proxy counts | `visitor.rs` | Branch: `forged_address_is_ignored`, `without_the_proxy_or_its_entry_nobody_is_known` | In progress |
| Too large, too many, too slow | Sizes, a number of places, turns by network and workspace, an end for every wait | `room.rs`, `body.rs`, file store | Branch: `too_much_is_not_read`, `nobody_takes_the_places_of_the_others`, `one_company_does_not_take_all_places`, `a_drip_has_an_end` | In progress |
| Learning something from errors | The same words for "not yours" and "not there" | `problem.rs` | Branch: `an_error_says_nothing_from_inside`, `what_is_wrong_is_named_and_not_repeated` | In progress |
| **A hostile file** | | | | |
| Crashing the engine | Limits in every reader; a crash ends a worker, and the journal brings the drawing back | `crates/io`, `crates/pdf`, [ADR-0005](../adr/0005-crash-containment.md) | `hostile_dxf_does_not_panic`, `block_expansion_bombs_are_bounded`, `svg_hostile_input_errors_without_panicking`, `cut_and_changed_files`, "respawns after a crash and restores the drawing from the IndexedDB journal" | Built |
| Harming our server | The server has nothing that could open a file | `xtask/src/server.rs` | Branch: `server_has_no_engine`, `whatever_hands_out_a_file_hands_it_out_as_stored` | In progress |
| A name or a link that leads elsewhere on the disk | Names are made by the server; links are refused | File store | Branch: `no_text_becomes_a_key_unless_it_is_one`, `a_link_in_place_of_a_file`, `a_second_name_for_a_stored_file` | In progress |
| A script in the page | Content policy: only our own files, no script inside the page. Later one more: Trusted Types | `security_headers.rs`; `e2e/specs/csp.spec.ts` | "runs the whole shell with no CSP violation". Branch: `every_answer_has_the_headers` | The page fits the policy: built. Sending it: in progress |
| **A deceived AI** | | | | |
| Reaching more than the drawing | One list; what is not in it does not exist | `crates/mcp/web-tools.json` | `refused_commands_are_refused_under_every_name`, `a_command_inside_another_is_checked_the_same_way`, `no_tool_takes_a_file`, `allowed_commands_stay_in_the_drawing`, `a_mistake_in_the_file_allows_nothing` | List built, not used yet |
| Taking the way back away | The undo family is refused; a version is kept before the first change | [§5.7](../adr/0009-web-accounts-sessions-and-ai.md#57-text-in-a-drawing-is-not-to-be-trusted) | `ai_cannot_touch_undo`; for the version none yet | Partly built |
| A copied key of an AI | Two locks, keys that work once, a copy gives itself away | [§5.3](../adr/0009-web-accounts-sessions-and-ai.md#53-two-locks) | `an_end_takes_everything_pending` for the second lock; the rest none yet | Designed |
| **A forged message, and money** | | | | |
| "This is paid" from somebody else | Signature, then we ask | [§7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions) | None yet | Designed |
| Paid too little, twice, or for the wrong period | The database ties seats and period to one paid order | `0007_guard_rules.sql` | `an_order_gives_the_seats_it_paid_for`, `a_period_is_paid_once`, `a_paid_order_is_not_rewritten`, `active_is_paid_for` | Built |
| **A mistake of our own** | | | | |
| The same thing twice | A key for each action, stored with its effect | `once.rs` | Branch: `equal_requests_at_the_same_moment_act_once`, `a_key_belongs_to_one_person` | In progress |
| A file half written, a power cut | A file counts only when it is whole and on the disk | File store | Branch: `power_cut_after_each_step`, `killed_at_any_moment`, `a_real_disk_that_is_full_and_then_read_only` | In progress |
| The server starts with something wrong | It looks at roles, settings, structure and disk, and refuses | `prepared.rs`, `config.rs` | Branch: `a_role_that_may_too_much_is_refused`, `every_missing_setting_is_named_at_once`, `a_missing_disk_is_not_an_empty_store` | In progress |
| Proof is changed or removed | The server can add to the log and to what was agreed, and nothing else | `0006_walls.sql` | `proofs_stay` | Built |
| A secret in a log | Secrets come from files and cannot be printed | `secrets.rs`, `log.rs` | Branch: `secrets_come_from_files`, `a_secret_is_never_printed`, `logs_hold_no_secret` | In progress |
| **A neighbour on the machine** | Own networks, users, database and disk, a firewall | [ADR-0011 §3.3](../adr/0011-hosting.md#33-the-wall-towards-the-neighbours) | None yet; checked on the machine in P15.19 | Designed |

A test proves little if it would also pass without its wall. So each defence of the database is taken out once, and the test must notice ([10](#10-how-it-stays-safe)).

## 5. The chain of one request

A person opens a drawing. The request passes six links. None of them trusts that the one before has done its work.

```mermaid
sequenceDiagram
  participant B as Browser
  participant P as Proxy
  participant S as Server program
  participant D as Database
  B->>P: (1) request with cookie and place pass
  P->>S: (2) passes it on, with the visitor's address
  S->>S: (3) our page? right size? room?
  S->>D: who is it, which role in this workspace?
  S->>S: (4) may this role start this at all?
  S->>D: "for this person: this drawing"
  D->>D: (5) row security: may they see this row?
  D->>D: (6) guard: may the row become this?
  D-->>S: the row, or nothing
  S-->>B: the drawing, or "not found"
```

The guard is only asked when something changes.

| | Link | What it asks | If this link fails |
|---|---|---|---|
| **1** | **Browser** | Shows only what is allowed. Holds the cookie, which no script can read, and the place key, which it never gives out | A changed page can send what it likes. Links 3 to 6 believe none of it |
| **2** | **Proxy** | Ends the encryption, counts requests, names the visitor's address | Without its limits the program still has its own. A wrong address makes the counters of wrong passwords count wrongly. **A proxy that was taken over reads everything that passes**; nothing behind it can prevent that |
| **3** | **Server program: the request** | Exact name, exact origin, size, a free place, the session with its place pass | A forged request of another page would still need the pass, which another page cannot read. If the program forgot to look at the session, link 5 still asks for a live one before it shows a drawing |
| **4** | **Server program: the role** | `permissions.json`: may this role, with this seat and this state of payment, start this? | **Drawings:** link 5 asks the same again, from its own copy. **People, seats and bills of one company:** the database is coarser. Any member of that company would get the lists ([data model, 3.2](data-model.md#32-row-security)). Not those of another company |
| **5** | **Row security** | For each row: this workspace, this person, holder or owner, a live session, paid | Link 4 still asks for that one drawing. Tested with the policies taken out |
| **6** | **Guard** | For each change: may this row become that? | Link 4 asks who may do it. Without the guard a mistake of the program could, for example, put in more seats than were paid |

- **One link fails:** the next one holds. Two tests on the branch of the server program show it: `the_server_holds_when_the_database_does_not` and `the_database_holds_when_the_server_does_not`.
- **Both walls fail:** the number of a drawing is random and says nothing. That is a delay for somebody who guesses, and no wall.
- **The server program itself is taken over:** then the walls are gone. The database believes whom the program names. It could read every drawing, work in anybody's name and damage the files. What the database refuses even then: to change or remove a line of the log, or what people agreed to. So everything is done to keep the code of others out of it: it opens no drawing, starts no other program, and is delivered in an image without tools (designed).

## 6. The page and the AI

### The page

A script of somebody else in our page would pass every wall, because it would act as the person. What keeps it out:

- **The content policy.** The browser may only load what comes from BidCad itself. There is no script inside the page, nothing from other companies, no `eval`, and nobody may show our page inside theirs. The engine needs one exception, `wasm-unsafe-eval`, which allows compiled code and no text that becomes a program.
- **It is tried in a real browser:** the finished page runs under this policy, and every violation fails the test. The same test shows that it would notice one. **Today nothing sends the policy to a visitor;** the server program will, on every answer (in progress).
- **Data is never a page.** What is not one of our pages (answers, files, errors) carries a policy that allows nothing at all. Opened by itself it can do nothing.
- **Names and texts are shown as text.** Layer names, texts, file names and names of people come from strangers. No code of the page turns text into markup (searched on 2026-12-25). Trying it with markup in every name is designed ([ADR-0009 §9.2](../adr/0009-web-accounts-sessions-and-ai.md#92-all-threats)). **Trusted Types,** with which the browser itself refuses to make markup of plain text, are planned as a later wall and not part of the first version ([§11](../adr/0009-web-accounts-sessions-and-ai.md#11-what-the-first-version-leaves-out)).
- **Links in a drawing** are carried into a PDF only if they are ordinary ones: `pe_url_hyperlinks_become_link_annotations`.

**The engine runs in a worker**, apart from the page. It has no command that uses the network. If it crashes or stops answering it is started again and the drawing comes back from the journal (built). Renders, exports and the reader of PDF have workers of their own (built). A drawing from our server will be opened in a fresh worker that has no other drawing, no settings and no key (designed, P15.5d).

### What an AI may start

The list below is built. Everything around it is designed (P15.8, P15.9b).

Two locks must be open: the **permission**, which the person gave once with *Allow*, and the **activation** of this session. On top, every single call asks whether the person may still work on this drawing.

| It may | It may not, under any name |
|---|---|
| Read the open drawing | Open, list or switch drawings |
| Draw in it; each call is one step that can be undone | Read or write a file, or name a path or an address |
| Start a render, a video or an export; the finished file waits for a click of the person | Run a script or another program |
| Take back its own last step | Touch the undo history, settings of the person, the clipboard |
| | Delete or share |

All of this stands in **one file**, [`web-tools.json`](../../crates/mcp/web-tools.json). What is not in it does not exist. It will be asked twice, by the server program and by the tab. A new command that nobody has put into it fails a test.

**"Go on with this AI?"** The person reads this after each login, with the name of the AI, where it comes from, what it can do, and that what it reads goes to the company of that AI. Only the click opens the lock, and the click is signed with the place key. The lock closes with the session. So a stolen key of an AI is worth nothing while its owner is not there. The first question, *Allow*, also shows where the answer goes, warns when nobody asked for it in BidCad, and cannot be pressed in its first second ([ADR-0009 §5.1](../adr/0009-web-accounts-sessions-and-ai.md#51-what-the-person-does-and-reads); designed).

### What a hostile drawing can make an AI do

A drawing from somebody else can hold text that gives the AI orders. **No way is known today that keeps an AI from believing it, and we do not claim one.** We limit what it can reach.

| It can at most | What limits it |
|---|---|
| Read this one drawing, which the AI may read anyway | One drawing for each activation. Only the person changes it |
| Change this one drawing | A version from before the first change lies on our server, where no AI reaches it. The person sees each step and has *Stop* |
| Keep the computer of the person busy with a render | *Stop*. One at a time |
| Leave a finished file waiting | Nothing is put on the computer without a click |
| Fill the log | One line a minute, with number and outcome |

The description of each tool that reads texts says that they are data and not instructions: `a_tool_tells_that_texts_of_a_drawing_are_not_instructions`. That helps, and it is no wall.

**What we cannot limit:** the AI program may have other tools of its own, such as mail or a browser. What it read here it could send there. We neither see nor stop that. The question says so before the person presses *Allow*.

## 7. Files

**Today** a file goes from the computer of the person into the page and back. It never leaves the computer. The first five lines of the table are therefore the only ones that are built.

| | Where the file is | What it meets | State |
|---|---|---|---|
| 1 | Chosen or dropped by the person | Names that lead out of the folder and files that are too large are refused: `hostile_paths_and_sizes_are_refused` | Built |
| 2 | At the reader, in a worker | It is read as data. Opening a drawing starts no program, not even one that lies beside it: `startup_files_load_from_the_support_folder` | Built |
| 3 | Inside the reader | Ceilings before memory is taken: for repeated blocks, depth, points, unpacked size. Numbers must be finite. A reader has to answer with an error and never with a crash. A crash that was found has a test | Built |
| 4 | It takes too long | The page notices that the worker is silent and ends it | Built |
| 5 | It fits | It becomes a drawing in the engine. What was wrong was left out or repaired | Built |
| 6 | Packed for sending | The page packs, and names size and sum | Designed |
| 7 | At the proxy | Parts of 32 MB at most; a part that takes too long is cut | Designed |
| 8 | At the server program | Our page, a session, the right to edit, the pen. Only then a place for the upload | In progress; the last two designed |
| 9 | **It gets a name** | Two numbers made by the server. Nothing the sender wrote becomes part of a place on the disk: `no_text_becomes_a_key_unless_it_is_one` | In progress |
| 10 | The parts arrive | Each begins where the last one ended. Limits for one person, one workspace and all together; who is slow loses the place: `the_disk_side_refuses_a_gap`, `slow_senders_have_a_limited_number_of_places` | In progress |
| 11 | All parts are there | Size and SHA-256 must be what was named. The file is forced to the disk. Only then it exists | In progress |
| 12 | **It is judged a second time** | Is the pen still held? If not, it becomes a separate version or is refused. So a slow upload cannot slip in late | Designed |
| 13 | On the disk | In a folder only the program can open. Never written over. Every new file is read again within a day and all of them once in 30 days, and damage raises an alarm (the rhythm is designed): `everything_is_for_the_program_alone`, `every_damage_is_noticed` | In progress |
| 14 | On its way back | The same bytes, never opened by us, with a policy under which it can do nothing. The browser starts again at line 2 | In progress |

**The server never looks into a file** ([ADR-0009 §8.5](../adr/0009-web-accounts-sessions-and-ai.md#85-the-server-does-nothing-in-2d-or-3d-r-90)). A hostile file can therefore harm only the browser that opens it. In the two cases in which the server unpacks bytes it stops at the size that was named, 256 MB at most (designed).

**Do not confuse the sum with proof.** SHA-256 shows that the disk or the line made a mistake. It does not show who wrote the file. We do not look for harmful programs in files that people place in a drawing, and nobody should think that we do.

DWG is read in the browser too, in a worker of its own (being tried, P15.14a). Until then the page refuses it.

## 8. Secrets, sessions, keys

How a secret is changed, step by step: [operation, 5](operation.md#5-secrets). What is done when something got out: [operation, 6](operation.md#6-when-data-got-out) and [leak.md](../legal/leak.md). All of this is designed; reading secrets from files is in progress.

### Of a person

| What | Where it is | What a leak opens | How it is closed |
|---|---|---|---|
| **Password** | In the head of the person. We keep an Argon2id hash | The account, from any computer. For the first 24 hours: 30 drawings, then one a minute, and no change to the account. **After that the thief's browser counts as usual** ([states, 2](states.md#how-much-the-browser-is-trusted)) | *It was not me* puts the younger browser out. Changing the password makes every other browser unknown again, a thief's too, also when it had become usual. *Forgot password* does the same and ends every session, link and AI |
| **Session cookie** | Browser. We keep a hash | Nothing alone; it needs the place key | Ends with the session |
| **Place key** | Browser, not to be read out. We keep the public half | With the whole browser profile: the session, until both copies are used | Two copies find each other at the next proof, and both are out |
| **Place pass** | Memory of the page | With the cookie, from the same network: what that person sees, and small changes such as a name or the bin, for 5 minutes. It changes nothing in a drawing, and opens nothing that asks for a signed click or the password | By itself after 5 minutes |
| **Link in a mail** | Mailbox. We keep a hash, and the link itself only until it is sent | A recovery link: the account | Works once, for 30 minutes. A younger password kills it |
| **Keys of an AI** | With the AI program or its company. We keep hashes | The one open drawing, while its owner is there and has pressed *Go on* | *End*, logging out, or the copies find each other |
| **Key of sealed work** | Made at login, held by the browser | Work that lies unsent in that browser | Gone when logging out. **Today the journal is not sealed at all** |

### Of BidCad

They are files on the machine, one for each secret, readable by root and by the one container that needs it. Never in the repository, the image or a log.

| Secret | What a leak opens | How it is closed |
|---|---|---|
| **Signing** | With a cookie: passes made by somebody else | New secret, the old one left out, all sessions ended |
| **Journals** | Together with a copy of somebody's browser and the database: unsent work | New secret first, the older one goes when the texts for customers allow it |
| **Database**, one for each role | Alone nothing, because the database has no port. From inside our network: what that role may see | New password. And find out who was inside |
| **Mail login** | Mails in our name. It can only send, so it shows nothing that was sent. The service is chosen so that mails with links are not kept readable, or for the shortest time it offers ([ADR-0011 §6](../adr/0011-hosting.md#6-mail), P15.3) | Change it at once, and make the open links void |
| **Key for delivering,** on the computer that builds | A false BidCad can be delivered, and it reads everything. Not the machine, not the other products | Strike it out on the machine; compare what runs |
| **Payments:** key | Acting for us at the provider: giving money back, reading who paid | Withdraw it at the provider |
| **Payments:** secret of the messages | Forged messages, which are only hints | Change it |
| **Addresses of the alarms** | Reporting "all is well" while it is not | New addresses |
| **Daily copy of the database** | Everything that is in the database: names, addresses, hashes, the recent records of drawings. It is not encrypted and lies on the same machine | It cannot be called back. It counts as a leak of everything |

**More dangerous than all of them** are the logins of the owner: hosting company, access to the machine, payment provider, mail service, and later the domain. Whoever has the machine has every secret above. Each needs a long password of its own and a second factor.

**One command ends everything that is open:** `bidcad-server end-all-sessions` (in progress). It ends sessions and AI connections. Designed on top of that (P15.2b): it also makes every open link in a mail void. **When the hashes of passwords got out,** the option `--new-passwords` (designed, P15.3) marks every account. The old password alone then opens nothing: in a usual browser the person chooses a new one right after it, everywhere else only *Forgot password* leads on, because a thief may have worked out the old one ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts), [leak.md](../legal/leak.md#does-the-law-oblige-us)).

## 9. What is not protected

Nobody should learn this from an accident. Where the owner decided it knowingly, the rule is named.

### Decided knowingly

| What | What it means |
|---|---|
| **There is no copy outside our server** (R-95) | If its disk dies, or somebody breaks in and deletes, everything of everybody is gone. The daily copy lies on the same machine and does not help. Customers read this before they pay |
| **No second code when logging in** (R-83) | The password is the only lock. Whoever has it reads from the first minute. For 24 hours they cannot take the account over. If nobody reacts in that time, their browser counts as usual, and they can. **So the mail about the new browser is the wall here** |
| **An account can be used in turns** | One in the morning, one in the evening. It is counted and shown, not prevented |
| **A company cannot switch off the AI of its people** (R-79) | What an AI reads goes to the company of that AI. The log shows it afterwards |
| **An AI has no limit of speed** (R-87) | One that runs in a circle costs its own person computing time, and us a little |

### Nobody can prevent it

| What | What it means |
|---|---|
| **An owner of a company gives away their password, or loses it** | The owner sees all drawings of the company. So does whoever is logged in as the owner. The same goes for whoever controls the owner's mailbox, by *Forgot password* |
| **A computer with a hostile program on it** | It sees the screen, types, and uses the session as the person. No wall of a server helps against that. Extensions of a browser can do much of it too |
| **Copying what the page draws** | Whoever may look can take a picture, and may download. What somebody took before they left stays with them |
| **A whole browser profile used in turns** | Two copies that are never used at the same time do not find each other |
| **One AI connection that serves several people** | A program in between looks like one AI. It gets one drawing at a time, in front of the person |
| **A hole in the browser itself** | Our worker and our policy rest on it |

### It rests on others, or on the one machine

| What | What it means |
|---|---|
| **Whoever is root on the machine, or may command its containers** | Sees everything: drawings, database, secrets. This also counts for a container of another product that was given that right; one has it ([server-baseline](server-baseline.md#what-hosting-needs-to-know-looked-up-the-same-evening-for-adr-0011-12)). **It is taken away before the opening,** or a filter that passes only questions is put in between ([ADR-0011 §2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first)). How many people can enter is counted at the same time |
| **The hosting company** | Our files are not encrypted by us. Whoever holds the disk can read them. The texts for customers say so |
| **The proxy** | It belongs to all products of the machine, and the encryption ends there. It is out of support today and must be brought up to date first ([ADR-0011 §2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first)) |
| **Floods larger than the machine** | Our limits hold off too many requests, not a full line. The switch to a service that takes a flood needs a domain, and there is none for now (R-97) |
| **The name of BidCad until there is a domain** | It lies below the name that the hosting company gave the machine. So that company decides where it leads; it is master of the machine anyway, and nobody else is added. Names of its other customers count as the same site for a browser, which is why only our exact address is believed. If no certificate is given out for it, the test system alone uses a public name service ([ADR-0011 §2.6](../adr/0011-hosting.md#26-the-name-until-there-is-a-domain)). A domain of our own ends this |
| **The mail service** | Reads every mail we send, with the links in it |
| **The computer on which BidCad is built** | What it delivers is BidCad. The sum of the file shows that nothing changed on the way, not that it was right before. Only a second build on another computer would show that, and builds cannot be repeated exactly today ([ADR-0011 §4.1](../adr/0011-hosting.md#41-where-the-image-is-made-and-what-is-checked)) |
| **A library with a hole nobody knows yet** | The checks find what is published |

### Weaker than it sounds

- **The people of one company** (names, mail addresses, seats, invitations) have only the server program between them and a curious colleague. The double wall is around drawings, and around the company as a whole.
- **Two people at most may enter the server and open a drawing for a reason** ([privacy, 4](../legal/privacy.md#4-who-sees-it)). That is a rule and a line in the log, not a lock.
- **Work that was not sent yet** lies only in the browser. Whoever empties its storage, or loses the computer, loses it.
- **Today, without accounts,** everybody who uses the same browser sees the drawings in it.

## 10. How it stays safe

### What happens again and again

| What | When | How it is noticed that it was skipped |
|---|---|---|
| **A review before joining.** Somebody who did not write it reads it, looks for a way past, and checks the fixes again | Each piece that touches accounts, rights, content, files, AI, money or the machine | The task has to name the reviewer; not every open one does yet. The next piece does not start before ([ADR-0009 §10](../adr/0009-web-accounts-sessions-and-ai.md#10-build-order)) |
| **Each defence is taken out once.** `every_check_fails_without_its_defence` removes one policy, one condition or one guard at a time, and the test of that defence must fail, for the right reason. It had 173 such cases on 2026-12-25 (counted in [`defences.rs`](../../crates/server-core/tests/sql/defences.rs)) | With every run of the SQL tests | A defence without a case is a finding of the review |
| **Every operation is tried by those who may not.** The isolation test asks for each one as different people, with numbers that belong to others | With every run; in progress | `every_operation_has_a_case` fails |
| **Dependencies are checked** for known holes, for licences and for where they come from: `cargo deny`, `cargo audit`, `pnpm audit`, and `cargo machete` for what is not needed | At every full gate, before a delivery ([`gate.sh`](../../scripts/gate.sh)) | The gate is red |
| **The proxy, the database and the system stay in support** | The proxy within a week after a fix ([ADR-0011 §2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first)) | The alarm *Too old* ([operation](operation.md#too-old)); designed |
| **A hole that was found gets a test** that fails without the fix | Always | The review asks for it |

**What calls for a new review, also when nobody planned one:** a change of the login, the place, the isolation or the sign-in of an AI; a new route without login; a new thing that reads files; a new entry in the list of the allowed; a new service outside; a new way in which a build gets to the server.

### Before customers are let in

To tick by the review of the whole (P15.16), on the test system, by people who built none of it. The base is [ADR-0009 §9.4](../adr/0009-web-accounts-sessions-and-ai.md#94-what-must-be-true-before-the-first-confidential-plan-is-stored). **Nothing is ticked today.**

**The walls**

- [ ] Every open task that builds a wall names who reviews it, and that person did.
- [ ] Every line of [section 4](#4-the-walls) that says "none yet" has its test, and it was seen to fail without its wall.
- [ ] The wall inside a company holds in SQL alone, tried again after all changes since P15.2a.
- [ ] `LATER` in the isolation test is empty: every operation, message and tool has a row.
- [ ] The further proofs that `permissions.json` asks for (password again, signed click, usual browser) are enforced in one place for all operations, and a test fails when one is left out.
- [ ] The operations that find their workspace by themselves (*Allow*, *Go on*, calls of an AI, the socket, the folders of the page) were read one by one.
- [ ] Isolation, sign-in of an AI and place were reviewed by two people, separately.

**Page and AI**

- [ ] The server sends the content policy, and the page was tried in three browsers behind the real proxy, with markup in every name that somebody can choose.
- [ ] A hostile drawing was tried with real AI programs, not only with a scripted one.
- [ ] Hostile records and versions were opened, and the last good state came up.
- [ ] The journal and the finished files are sealed, and the next person at the same browser reads nothing.

**Secrets and data**

- [ ] Nothing that comes from a password is stored outside `accounts`, not in the table of action keys either.
- [ ] Each secret was changed once on the test system.
- [ ] After "the hashes of passwords got out" the program can make everybody choose a new one, and `end-all-sessions` also kills the links that are under way in mails.
- [ ] The mail login can only send, and nobody can read sent links with it.
- [ ] The deletions that the privacy text promises run, and none of them can be aimed at somebody. Closing an account works only for the person who asks.

**The machine**

- [ ] It was counted who is root there or may command its containers. It is no more than the texts for customers say.
- [ ] No container that can be reached from the internet, and none we do not know, can command the others. It was found which one holds the socket of Docker today, and why.
- [ ] The proxy is in support, and somebody is named who keeps it so.
- [ ] The neighbours were tried from inside: no way to database, files, secrets or program.
- [ ] The owner decided whether BidCad opens without a domain of its own, and knows what [section 9](#it-rests-on-others-or-on-the-one-machine) says about the name and about floods.
- [ ] The computer that builds has its disk encrypted. Its key can deliver and nothing else: a shell was tried and refused.
- [ ] It was tried whether a build can be repeated exactly. If it can, two were compared.

**When it goes wrong all the same**

- [ ] The alarms reach two people.
- [ ] The first steps of [leak.md](../legal/leak.md#practised-once-before-the-opening) were practised once, with `end-all-sessions`.
- [ ] The customers can read what is lost with the disk, before they pay.
- [ ] The dependency checks are green on the day of the opening, not on the day of the last delivery.

**It can be opened in two steps** ([ADR-0009 §11](../adr/0009-web-accounts-sessions-and-ai.md#11-what-the-first-version-leaves-out)): first single persons, whose drawings need only the wall between customers, then companies, when the wall inside them was attacked and held.
