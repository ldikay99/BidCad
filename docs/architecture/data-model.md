# Data model: what the database keeps

State of this document: 2026-12-25. Words as in the [glossary](glossary.md). The truth is the SQL in [`crates/server-core/migrations`](../../crates/server-core/migrations/README.md). Where this text says something else, the text is wrong.

| Mark | What it covers here |
|---|---|
| **Built** | The tables, their rules, the walls, the guards and the functions of migrations 0001 to 0007, and the files of values: [`permissions.json`](../../crates/server-core/permissions.json), [`prices.json`](../../crates/server-core/prices.json), [`history.json`](../../crates/server-core/history.json). They have SQL tests in `crates/server-core/tests/sql`. **No program that a person uses works with them yet** |
| **In progress** | The server program (branch of task P15.2b: connections, transactions, keys against doubles, checks at start, one clean-up job, migration 0700) and the file store (P15.5e) |
| **Designed** | Everything else. Above all the functions that write what is in a drawing, and almost every job that deletes something |

Sections: [the whole](#1-the-whole-on-one-page) · [the groups](#2-the-groups) · [the walls](#3-the-walls) · [the order of locks](#4-the-order-of-locks) · [how long things stay](#5-how-long-each-thing-stays) · [drawings and files](#6-where-drawings-history-and-files-lie) · [changing the database](#7-how-the-database-changes)

## 1. The whole on one page

```mermaid
flowchart TB
  people["Workspaces, people, seats<br/>who belongs where<br/>4 tables"]
  accounts["Accounts and sessions<br/>who is logged in<br/>7 tables"]
  paying["Paying<br/>what was bought and agreed<br/>4 tables"]
  drawings["Drawings<br/>what is known about each one<br/>9 tables"]
  ai["AI connection<br/>which AI may work<br/>4 tables"]
  log["Log, keys, mails<br/>4 tables"]
  files["Files on our disk<br/>versions, blocks, pictures"]
  accounts -->|"belongs by a membership"| people
  people -->|"a workspace pays"| paying
  people -->|"a workspace owns"| drawings
  accounts -->|"holds and writes"| drawings
  paying -->|"its state decides the rights"| drawings
  accounts -->|"lets one AI in"| ai
  drawings -->|"names its files"| files
  people -->|"what happened"| log
```

The database has **32 tables**, all in the schema `bidcad`. There are six groups:

- An **account** is one person. It logs in and gets a **session**.
- A **workspace** owns drawings. It is one person alone or a company. In the database it is called `tenant`. A person belongs to it by a **membership** and works in it with a **seat**.
- A workspace pays a **subscription**. Each purchase is an **order**.
- A **drawing** belongs to one workspace. The database keeps what is known about it and its recent records. The large pieces are **files** on the disk, not in the database.
- An account can let one **AI** in.
- The rest serves the others: the **log**, the keys against doing something twice, the mails to send.

Three habits run through all tables:

- Numbers of rows are random (version 4). They say nothing about time or order. Every table has `created_at`.
- Every table of a workspace carries `tenant_id`, and a key from one such table to another includes it. Inside a drawing a key includes the drawing too. So a row cannot lean on something of somebody else.
- Secrets (cookies, links in mails, tickets, keys of an AI) are stored as hashes only. A password is stored only as an Argon2id hash, and the database refuses anything that does not look like one.

## 2. The groups

"The database keeps" names what is refused by the database itself, whatever the program does. What the program must do by itself is said below each table. Who may see and change each table stands in [section 3.3](#33-which-role-touches-which-table).

### 2.1 Accounts and sessions

Tables: built. Signing up, logging in and the proof of a place: designed (P15.3, P15.4).

```mermaid
erDiagram
  accounts ||--o{ sessions : "logs in"
  accounts ||--o{ known_browsers : "used in"
  accounts ||--o{ mail_tokens : "gets links"
  accounts ||--o{ login_tickets : "is asked"
  sessions |o--o{ login_tickets : "the one that was shown"
  accounts ||--o{ new_browser_opens : "opened from a new browser"
  guess_counters {
    bytea subject PK "linked to nobody"
  }
```

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `accounts` | One person, one mail address | random number | One account for each address, however it is written in capitals. Country and state as two capital letters |
| `sessions` | An account logged in at a place | random number; the hash of the cookie is unique | **At most one live session for each account.** Ended and the reason go together, the reason is one of ten. At most 8 pairs of proof and 3 networks. The five fields of a running job are all there or none |
| `known_browsers` | A browser in which this account was logged in | hash | Goes with its account |
| `login_tickets` | The step between the right password and "go on here" | hash | The session it names belongs to the same account |
| `mail_tokens` | A link in a mail | hash | For confirming, recovering, or undoing a change of address |
| `guess_counters` | The wrong tries of one account or network in one span of time | subject and start | The subject is 32 bytes made with a secret of the server, so no address stands there in plain words |
| `new_browser_opens` | A drawing that a new browser opened | account and drawing | Each pair once |

In words: an account can have many sessions over time, but only one that has not ended. That one index is the promise "one place at a time". An ended session stays as a row. It is how the account page can list the places of the last 30 days.

The `epoch` of an account is a number. Recovery and a new password raise it, so that every older link, ticket and known browser stops counting. A mark that is still to come (`new_password_since`, P15.3) makes a person choose a new password at the next login, after a leak. The program does the comparing, and it also judges whether something has expired. The database keeps `expires_at` and no more.

### 2.2 Workspaces, people, seats

Tables and guards: built. The pages and routes of a company: designed (P15.10).

```mermaid
erDiagram
  accounts ||--o{ memberships : "belongs by"
  tenants ||--o{ memberships : "has people"
  tenants ||--o{ seats : "has seats"
  accounts |o--o{ seats : "sits on"
  payment_orders |o--o{ seats : "paid for"
  tenants ||--o{ invites : "invites"
  seats |o--o{ invites : "kept for"
```

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `tenants` | A workspace: one person alone, or a company | random number | Which of the two it is. `storage_used` is for our own list and is never a limit |
| `memberships` | An account belongs to a workspace, with one role | random number | One live membership for each account and workspace, at most one live owner. **A membership is never removed, and an ended one never comes back** |
| `seats` | One seat that was bought. Without an account it is free | random number | One seat for each person in a workspace. A new one comes only with a paid order, and never more than are paid for today |
| `invites` | A link to join a company, for one mail address | hash | One open invitation for each address and workspace. It lives 7 days at most, only its own confirmed address can accept it, and it is never rewritten |

In words: the role is one of owner, administrator or member, and it stands on the membership. The seat is a row of its own. So a person can belong to a company without a seat.

**Who may change what** (the guards, [3.5](#35-the-guards)):

| Change | Who |
|---|---|
| Another role | The owner. The owner's own role never changes |
| End a membership | The owner anybody; an administrator a member or themselves. The owner leaves last |
| Buy a seat | The owner, or a job after a payment. A job may also give a free seat to the owner |
| Give a seat or take it back | The owner; an administrator for members and for themselves. Somebody who joins takes the free seat that their invitation names |
| Remove a seat | The owner. A job, when its time is over |
| Write an invitation | The owner; an administrator for members only |

When a membership ends, the database itself withdraws the invitation to that person and those that the person wrote. An invitation written before a goodbye never counts after it.

**Not kept by the database yet, designed for P15.10:**

- That a seat goes to a **different** person only once in 30 days. The columns are there (`last_given_to`, `last_given_at`). A guard is to keep the rule like the other rules of seats, with the exceptions of [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies): the same person again, the owner for themselves, an invitation nobody accepted. It then writes these columns itself. Today whoever may move a seat can change them, and `ends_at`, in the same step.
- That a member or administrator may end **their own** membership. Today the guard refuses a member.

### 2.3 Paying

Tables and guards: built. Buying, renewing, the payment provider and all mails: designed (P15.11).

```mermaid
erDiagram
  tenants ||--o| subscriptions : "pays"
  tenants ||--o{ payment_orders : "orders"
  payment_orders |o--o{ seats : "pays for"
  payment_orders |o--o{ accepted_texts : "agreed with"
  accounts ||--o{ accepted_texts : "agreed"
  tenants ||--o{ payment_reminders : "is reminded"
  accounts ||--o{ payment_reminders : "gets"
  mail_outbox |o--o{ payment_reminders : "went by"
```

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `subscriptions` | What one workspace pays: state, price, seats, period | the workspace | It begins `pending`, without seats and period. It becomes `active`, or gets another period, only with an order that paid for exactly that period, which is not over. `blocked` is never lifted by the server |
| `payment_orders` | One purchase of ours | random number | It begins `open` and never comes back to it. Once paid it is not rewritten. The periods of open and paid first purchases and renewals never overlap. One open purchase for each workspace |
| `accepted_texts` | That somebody agreed to a text, in one version | random number | The server can add, and can neither change nor remove. The time is the database's |
| `payment_reminders` | A mail that the law wants before money is taken | workspace, end of the period, kind, days before | Each one once. After it went out the server cannot change it |

In words:

- The **order** is written before anybody pays. Which state may follow which is listed in [the README of the migrations](../../crates/server-core/migrations/README.md#guards) and drawn in [states 5](states.md#5-order). `failed` can still be paid. `given_back` means all of the money; if only a part went back, the state stays and the amount is noted. What was given back never gets smaller, and the number of a payment, once written, stays.
- Sums are whole cents. Tax and total are both known or both not, and total is net plus tax. The address for the bill is complete or absent.
- **Prices are not a table.** They are in `prices.json`, and a subscription keeps the number of the price it was bought with.
- When the state no longer allows editing (`read_only`, `disputed`, `blocked`), the database closes the pens of the workspace in the same step. `payment_failed` still allows it. That the 7 days end, and the state then becomes `read_only`, is a job (designed).

### 2.4 Drawings, pens, records, versions, uploads

Tables, walls and the bin: built. Writing records, versions and pens: designed (P15.5b). The files themselves: in progress (P15.5e).

```mermaid
erDiagram
  tenants ||--o{ drawings : "owns"
  accounts |o--o{ drawings : "holds"
  drawings ||--o| drawing_leases : "one pen"
  sessions ||--o{ drawing_leases : "writes with"
  drawings ||--o{ drawing_ops : "recent records"
  drawings ||--o{ drawing_history : "older records"
  drawings ||--o{ drawing_versions : "versions"
  drawing_versions ||--o{ version_files : "uses"
  drawings ||--o{ blobs : "files"
  drawings ||--o{ uploads : "on their way"
  blobs ||--o{ drawing_versions : "holds"
```

The diagram leaves some lines out: a block of older records and a used file each point to a file too, and a file can be a difference to another file of the same drawing.

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `drawings` | One drawing: name, holder, newest record | random number | A new holder belongs to the workspace. The holder's view begins no later than the newest record. The bin closes the pen |
| `drawing_leases` | The **pen** of a drawing | workspace and drawing | One pen for each drawing, at most one open pen for each session. A closing pen has an end time |
| `drawing_ops` | One record: what one step changed | workspace, drawing, number | The number is unique, and so is the pair of journal and place in it: the same batch twice counts once. At most 256 KiB of body |
| `drawing_history` | A block of older records, packed into one file | workspace, drawing, first number | It runs forward. Its file cannot go while the block names it |
| `drawing_versions` | The whole drawing as it was after a step | workspace, drawing, number | Kind and rank from a fixed list. One version of the start, one mark for each step |
| `version_files` | A file that a version uses, such as a placed picture | version and path | Goes with its version |
| `blobs` | One file on our disk: size, sum, place | workspace, drawing, number | Equal content is stored once **inside one drawing**, never across drawings. Its place begins with the workspace. It unpacks to at most 256 MiB |
| `uploads` | A file on its way | random number | Open, finished or refused. A session that has ended finishes at most one |
| `drawing_rights` | One thing that is allowed: state of payment, holder or owner, with or without seat | all four | A copy of `permissions.json`. Only a migration changes it |

What `drawing_rights` says, once the change below is in:

| State of the subscription | Holder with a seat | Owner of the workspace with a seat | Owner without a seat |
|---|---|---|---|
| `active`, `payment_failed` | look, edit, use | look, edit, use | look |
| `read_only`, `disputed`, `blocked` | look | look | look |
| `pending` | nothing | nothing | nothing |

A holder without a seat gets nothing. **Today the table still has a fourth word**, `download`, in every line but the one of the owner without a seat while it is paid. It was decided on 2026-12-25 that whoever looks may download ([ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)); a migration of P15.2b takes the word out.

In words:

- **Who sees a drawing:** its holder and the owner of the workspace, as far as the table above allows. An administrator sees no drawing of others.
- **What belongs to a drawing is seen only with it.** The holder sees from `holder_from_seq` on: the version at that place and the records after it. So somebody who got a drawing passed on does not see its past. The owner sees all of it, also the versions marked for the owner alone.
- **A file is seen only through what uses it:** a version, a file of a version, or a block. So the hidden past stays hidden in the files too.
- **Who changes:** the server program can make a drawing with the person as its holder, rename it, and put it in the bin with `bin_drawing()`. It cannot write records, versions, files or pens at all. Those will be written by functions of the database (`take_pen`, `append`, `begin_upload`, `finish_upload`; designed). The tests use stand-ins for them.

### 2.5 AI connection

Tables: built. Sign-in of an AI and the passing on of calls: designed (P15.8).

```mermaid
erDiagram
  oauth_clients ||--o{ oauth_requests : "asks"
  accounts |o--o{ oauth_requests : "allowed by"
  sessions |o--o{ oauth_requests : "allowed in"
  oauth_clients ||--o{ ai_connections : "is let in"
  accounts ||--o{ ai_connections : "lets in"
  sessions |o--o{ ai_connections : "go on"
  ai_connections ||--o{ ai_tokens : "has keys"
  ai_tokens |o--o{ ai_tokens : "renews"
```

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `oauth_clients` | An AI program, as it describes itself | the address of that description | A name of 40 signs at most, 1 to 50 addresses to answer to |
| `oauth_requests` | The question "may this AI?" | random number | What *Allow* sets (account, session, epoch, code) is set together or not at all. Allowed only in a live session |
| `ai_connections` | That one AI program may work for one account | random number | **At most one connection that is not ended for each account.** An ended one is never active. *Go on* only in a live session |
| `ai_tokens` | A key of the permission | random number; the hash is unique | For access or for renewal. Removing a key removes those renewed from it |

In words: there are two locks. The row of the connection is the permission. The column `active_session` is the *Go on*: when that session ends, `end_session()` empties it, and a sign-in that was allowed there and not yet fetched is dead. Records and versions note which connection made them.

### 2.6 Log, keys, mails

Tables: built. The job that clears old keys: in progress. Sending mails: designed.

```mermaid
erDiagram
  tenants ||--o{ audit_log : "what happened"
  accounts |o--o{ audit_log : "who and about whom"
  accounts ||--o{ storage_growth : "grows by the hour"
  action_keys {
    text actor PK "an account or a word"
    text key PK
  }
  mail_outbox {
    uuid id PK "waits to be sent"
  }
```

| Table | A row is | Key | The database keeps |
|---|---|---|---|
| `audit_log` | One line of what happened, never the content | random number | Only lines about drawings, and about our own help, name a drawing. A line of our help must say which drawing and why. The server can add, never change or remove |
| `action_keys` | One action that must not happen twice, with its answer | who and key | It expires after 7 days |
| `mail_outbox` | A mail to send | random number | Sent or given up, not both. A finished mail holds no link any more |
| `storage_growth` | What an account added in one hour | account and hour | Only functions of the database touch it |

In words:

- **The log** is read by the owner of the workspace, all of it, and by an administrator, the lines about people only. Nobody else reads it yet. Designed (P15.20b): everybody also reads the lines about themselves, and each time we opened a drawing they hold. No role of the server can write a line of our own help today (the tool for it is designed, P15.20b).
- **Keys:** the row holds a keyed sum of the request, so that another request with the same key is noticed. Fields with a password are left out of it (to be changed in P15.2b). Key, effect and answer go into the database in one transaction, so there is never a half-done one ([processes, 18](processes.md#18-the-same-thing-arrives-twice)).
- **There is no table of jobs.** A job looks in the tables for what is due.

## 3. The walls

The server program checks who may do what. That is the first wall. The database checks again by itself. That is the second. This section is about the second. It is built.

### 3.1 The roles

| Role | Who logs in as it | What it is for |
|---|---|---|
| `bidcad_app` | The server program | Drawings and what belongs to them |
| `bidcad_auth` | The server program | Accounts, sessions, companies, payments, AI connections. No content of any drawing |
| `bidcad_owner` | Whoever runs the migrations. Never the running server | Owns the tables |
| `bidcad_rules` | Nobody | Owns the functions of the database and ignores row security inside them |
| `bidcad_backup` | Only for the copies on the machine: each day, and before a change of the structure | Reads everything, changes nothing |

The administrator of the database runs [`setup/roles.sql`](../../crates/server-core/setup/roles.sql) and [`setup/database.sql`](../../crates/server-core/setup/database.sql) once. The two roles of the server own nothing, are members of no other role and cannot ignore row security. A new function may be called by neither of them until a line says so. The server is to check the two roles at every start and refuse to run (in progress).

*Everyday example:* a mistake in the page that lists drawings cannot give out passwords. The role it uses has no right to the table of accounts.

### 3.2 Row security

Row security means that the database adds a filter of its own to every question about a table.

Each transaction first says **who asks**: the workspace, the account, the session. These values last until the transaction ends. A value that is not set matches no row.

It is on, and forced even for the owner of the tables, for 19 tables: the 16 of a workspace (those with `tenant_id`), then `tenants`, `action_keys` and `new_browser_opens`. The other 13 have none. There the roles are the wall: the role for content has no right to them, except to read `drawing_rights`.

The database reads role, seat, state of payment and, for drawings, the live session **itself** (`may()`). The server program says only who asks, never what they are allowed to do.

*Everyday example:* somebody of another company guesses the number of a drawing. They get nothing, the same nothing as for a number that does not exist. And if the program forgets to filter the list of drawings, each person still gets only what they may see.

**What it does not do.** The database believes the account that the program names. It protects against a forgotten check, not against a program that somebody has taken over. It is also coarser than the program in some places:

| The database lets | The program must still |
|---|---|
| `bidcad_auth` read every account and session: these tables have no row security | Ask only for the person it is working for |
| Any live member read the people, seats, invitations and subscription of their workspace, through `bidcad_auth` | Show lists only to owner and administrator, and members only the state of payment |
| `end_session()` end any session it is given | Check who may end it |
| A membership be enough for companies and money, without looking for a live session | Check the session |

### 3.3 Which role touches which table

"Read", "add", "change", "remove". A dash means no right at all. Where row security is on, a role reaches only its rows.

| Tables | `bidcad_app` (content) | `bidcad_auth` (accounts) |
|---|---|---|
| `accounts`, `known_browsers`, `mail_tokens`, `login_tickets`, `guess_counters`, `mail_outbox`, `oauth_clients`, `oauth_requests`, `ai_connections`, `ai_tokens` | – | read, add, change, remove |
| `sessions` | – | read, add, change some columns. Ending only by `end_session()` |
| `tenants` | – | read, add, change the name |
| `memberships` | – | read, add, change role and end |
| `seats` | – | read, add, change, remove |
| `invites` | – | read, add, mark accepted or withdrawn |
| `subscriptions`, `payment_orders` | – | read, add, change |
| `accepted_texts` | – | read, add |
| `payment_reminders` | – | read, add, note that it was sent |
| `drawing_rights` | read | read |
| `drawings` | read, add, rename. Bin only by `bin_drawing()` | – |
| `drawing_ops`, `drawing_history`, `drawing_versions`, `version_files`, `blobs`, `drawing_leases`, `uploads` | read, some columns hidden | – |
| `new_browser_opens` | read and add its own | – |
| `audit_log` | read, add lines about drawings | add |
| `action_keys` | read, add, store the answer, only its own | the same, and remove |
| `storage_growth` | – | – |

The hidden columns are the number of the session in records and versions, and the hashes of pen and ticket. Of uploads a session sees only its own.

**The functions of the database** that the two roles may call. They run with the rights of `bidcad_rules`, look at who asks by themselves, and are the only way to do what they do:

| Function | Who calls it | What it does |
|---|---|---|
| `may(action, relation)` | Both, and the walls | Says whether this person may, from membership, seat and payment |
| `my_role()` | `bidcad_app`, for the wall of the log | The role of the person who asks in this workspace, or nothing |
| `here()`, `owned()` | `bidcad_auth`, and its walls | The workspace, if the person who asks belongs to it, or owns it |
| `bin_drawing(drawing, away)` | `bidcad_app` | Into the bin and back. Closes the pen first |
| `end_session(session, reason)` | `bidcad_auth` | The one way a session ends |
| `lock_people(accounts)`, `lock_order(order)` | `bidcad_auth` | [Section 4](#4-the-order-of-locks) |
| `migrations_that_ran()` | `bidcad_auth` | What ran, for the comparison at the start |
| `take_pen`, `append`, `begin_upload`, `finish_upload`; `leave`, `hand_over`; `close_account`, `close_workspace`, `delete_what_is_due` | – | Designed: P15.5b, P15.10, P15.20b |

### 3.4 "Nobody asks"

Some work has no person: a job, a message of the payment provider, somebody who is just signing up. Such a transaction says so aloud (`bidcad.nobody` = `on`, and no account). Only then the workspace it names counts as it is, for the tables of companies and payments. With an account set, the word has no effect.

It does not open drawings: their wall asks for a person. And when nobody asks, the guards refuse a change of a membership and a new invitation.

*Everyday example:* the message "this order is paid" arrives at night. Nobody is logged in. The program says that nobody asks, names the workspace and notes the payment. A request of a person in which the program **forgot** to say who asks does not say "nobody" either, and so it gets nothing.

### 3.5 The guards

Row security says **which rows** somebody reaches. A guard says **what a row may become**. Guards are triggers of the database. They hold for the two roles of the server and for the functions of `bidcad_rules`. The migrations and the administrator are free, except from the two guards that ask whether a holder and a session are there.

| Guard on | Refuses | Everyday example |
|---|---|---|
| Memberships | The changes not listed in [2.2](#22-workspaces-people-seats), joining without an invitation, removing | An administrator tries to make themselves the owner |
| Seats | More seats than are paid for, a seat for a stranger, taking a seat that is not theirs to take | A company paid for three seats and a fourth is put in |
| Invitations | A rewrite, acceptance by another address, more than 7 days | An invitation is passed on to a friend, who tries to accept it |
| State of payment (two guards) | "Active" without a paid order; lifting `blocked` | A late payment arrives for a company that we blocked. It stays blocked |
| Orders | Going back to `open`, rewriting a paid one | An old message says that a paid order is still open |
| Holder of a drawing (two guards) | A holder who does not belong | A drawing is passed to somebody who left a second ago |
| *Go on* and *Allow* | A session that has ended | *Go on* is pressed in a tab whose session just ended |

Beside them, four triggers **close pens** in the same step, whoever changes the row, the administrator too: when a seat loses its person, when a role changes or a membership ends, when the payment no longer allows editing, and when a drawing gets another holder or goes into the bin. The pen then has 5 seconds for the last records, a drawing in the bin none.

*Everyday example:* the owner takes a seat away while its person is drawing. The last records arrive within 5 seconds. After that this pen writes nothing.

A refusal carries a code: `42501` this person may not, `23514` this must not happen at all, `55000` the locks were taken in the wrong order or not at all.

## 4. The order of locks

A transaction that changes a row holds it until it ends, and others wait. If one holds A and wants B while another holds B and wants A, both wait for ever. The database then ends one of them with an error (a **deadlock**). So **every transaction takes its locks in this one order**, leaving out what it does not need:

1. Action key
2. Company (the workspace)
3. Payment: the order, then the subscription
4. Account
5. Session
6. Membership
7. AI connection
8. Sign-in request of an AI
9. Invitation
10. Seat
11. Pen
12. Upload
13. Drawing

Payment comes early because a failed payment closes pens, and taking a pen is to read the payment first.

**Rules that follow:**

- **`lock_people(everybody concerned)`** is called first by whoever changes memberships, roles or seats, writes or withdraws an invitation, or passes on a drawing. It locks accounts, sessions and memberships of these people and of the person who asks, each in a fixed order, and says who belongs, with which role. It is called once, before any `end_session()`. A change without it, a call that comes too late, or a second call that brings somebody new is refused. Ending a session alone, joining and founding need no call.
- **`lock_order(order)`** is called before `lock_people` by whoever puts seats in. It locks the order and then the subscription, and says how the order stands. So everything about the payment of one workspace goes one after the other.
- **`end_session(session, reason)`** is the one way in which a session ends. It ends the session, stops the AI, closes the pen and limits the uploads, in that order. It leaves 5 seconds for the last records and 10 minutes to finish uploads, and for a reason of safety (`recovered`, `not_me`, `two_copies`, `by_us`) nothing.
- Whoever changes the holder of a drawing, or puts it in the bin, closes the pen before touching the drawing.
- *Go on* and *Allow* lock the session first, then their own row.
- Whoever removes a seat locks its invitations first.
- Rows that other rows point to are locked `for no key update`, never `for update`. A save needs a light lock on the account and session it names, and a stronger one would stand against it.

The note that `lock_people` was called only **finds a forgotten call**. It proves nothing, so the guards lock the rows they rely on themselves. [`tests/sql/deadlocks.rs`](../../crates/server-core/tests/sql/deadlocks.rs) shows each rule with the right order and the wrong one.

### Two people at the same moment

The owner takes a member's seat away. In the same moment that member puts a drawing in the bin.

```mermaid
sequenceDiagram
  participant O as Owner
  participant D as Database
  participant M as Member
  O->>D: lock_people for the member
  M->>D: put my drawing in the bin
  Note over D,M: waits for the lock on the session
  O->>D: end_session of the member
  O->>D: take the seat back
  O->>D: commit
  D-->>M: nothing done, you may not
```

1. The owner's transaction locks the accounts, sessions and memberships of both.
2. The member's transaction wants to read their session and must wait.
3. The owner ends the session, takes the seat and commits.
4. Now the member's transaction goes on. It looks again, finds that the session has ended, and does nothing.

Without step 1, taking the seat first could go wrong. The owner would hold the seat and the pen and want the session, while the member holds the session and waits for the seat: a deadlock. This is why the database refuses such a change without `lock_people`.

## 5. How long each thing stays

The database deletes almost nothing by itself. What removes things are background jobs, and of these very little is built. **"The job of deleting"** is the one of P15.20b: every hour it calls `delete_what_is_due()`, which finds by its own columns and clock what is over ([below](#deleting-an-account-or-a-company)).

Where the time comes from: **P** = the [privacy text](../legal/privacy.md) §2, **A** = [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md), **S** = the SQL.

| What | How long | Who deletes it | State of the deleting |
|---|---|---|---|
| Logins (`sessions`) | 90 days after the end (P). The account page lists 30 days (A) | The job of deleting | Designed |
| Known browsers | With the logins (P). No column says when one ends yet | The job of deleting | Designed |
| Login ticket | Good for 5 minutes, once (A). The row goes a day later | The job of deleting | Designed |
| Link in a mail | 24 hours to confirm, 30 minutes to recover, counted from sending, 7 days to undo (A). The row goes a day later | The job of deleting | Designed |
| Counters of wrong tries | They count per hour or day (A). The rows go a day later | The job of deleting | Designed |
| Account never confirmed | 30 days, then whole, with its empty workspace (A) | The job of deleting | Designed |
| Account | As long as it exists. After *Delete my account* gone within 60 days (P); a number stays while something names it (A) | The job of deleting | Designed, [see below](#deleting-an-account-or-a-company) |
| Mail to send | Its link and fields are emptied when it is sent or given up (S). The row 30 days (P) | Emptying: whoever sends. Row: the job of deleting | Rule built. Jobs designed |
| Action keys | 7 days (S) | The server, every hour | In progress |
| Membership | Not removed (S), ended ones neither. They go with the company (P) | The job of deleting | Guard built. Removing designed |
| Seat that was given up | Until the next renewal (A) | P15.11 | Designed |
| Invitation | Good for 7 days at most (S). The row 30 days more (P) | The job of deleting | Limit built. Removing designed |
| Order | 7 years after the payment, with name and address of the bill (P) | The job of deleting | Designed |
| What was agreed to | **3 years, or 1 year after the end of the subscription if that is longer** ([N1](../legal/README.md#3-what-the-program-must-do-because-of-the-law), S). The privacy text still says longer and is to follow | The job of deleting | Designed |
| Reminder that went out | 3 years (P, S) | The job of deleting | Designed |
| Log | As long as the account or company exists (P) | With them | Designed |
| AI connection | Until ended, or 30 days unused; then 90 days (P) | Ending: P15.8. Removing: the job of deleting | Designed |
| Keys of an AI, questions of sign-in | Each has its `expires_at` (S). The row goes a day later | The job of deleting | Designed |
| Right to finish an upload after its session ended | 10 minutes, none for a reason of safety (S) | Ended by `end_session()` | Built |
| Right of a pen after a right ends | 5 seconds, none for safety or the bin (S) | Ended by triggers and `end_session()` | Built |
| Unfinished file on the disk | Thrown away after 24 hours without a sign of life, after 48 hours in any case (branch of P15.5e) | File store | In progress. No program calls it yet |
| Rows of uploads, descriptions of AI programs | Uploads with their session, 90 days after its end. A description when no connection names it | The job of deleting | Designed |
| Drawing | As long as the person keeps it. No date of deletion for who stopped paying (P, A) | – | – |
| Drawing in the bin | 30 days; then marked removed, the bytes up to 30 days later (A, P) | P15.5b | Bin built. Jobs designed |
| Single steps | The last 1,000; they go 200 at a time (A) | P15.5b | Designed |
| Marks, version of the start, separate, before an AI, at a passing on, with a name | As long as the drawing (A) | – | Designed. The name: P15.5b |
| Newest version, versions in between | Until there is a newer one; until their step is not among the last 1,000 (A) | P15.5b | Designed |
| A file nobody needs | Marked first (`removed_at`), the bytes 30 days later, because there is no copy (S) | P15.5b | Designed |
| What a new browser opened | Counted over 24 hours (A). The rows have no end; the server cannot remove them | With the drawing or account | Table built |
| Growth per hour (`storage_growth`) | Two days: it is looked at by the hour and by the day (A) | The job of deleting | Designed |
| Copy of the database | The two newest of each day, and one from before a change of structure ([ADR-0011 §4.6](../adr/0011-hosting.md#46-the-daily-copy-of-the-database)). All on the same machine | A timer of the machine; the delivery | Designed |

The technical records of the server (30 days) and letters to us (2 years) have times too (P). They are not in the database.

### Deleting an account or a company

Designed: P15.20b, the company P15.10 · [ADR-0009 §6.1](../adr/0009-web-accounts-sessions-and-ai.md#61-leaving-by-oneself-closing-a-company-deleting-an-account) · step by step: [process 20](processes.md#20-an-account-is-deleted)

An account is leaned on. Steps and versions in a company drawing name their author, an ended membership stays, an order stays for years. So the row of such an account cannot be removed, and it is **emptied**:

| | What stays | What goes |
|---|---|---|
| **An account that never confirmed** | Nothing | The account, its workspace, what it agreed to |
| **A person who worked alone** | Until their times are over: orders, agreed texts with the last day of the subscription, reminders, and the bare numbers of account and workspace | Everything else, drawings and files too |
| **A person who was in a company** | The same, and in that company: its drawings, its log, and the name at the steps, kept in the ended membership (`memberships.name`) | The rest of the account |
| **A company** | Until their times are over: orders, agreed texts with the last day of the subscription, reminders, and its bare number | Its drawings, files, people, seats, log |

The click only writes `closed_at` and ends every membership; from then on the walls show nothing to anybody. The deleting is done by `delete_what_is_due()`. It is given **no name**, so a mistake in the program cannot hit the wrong one. No role of the server gets a new right to remove for this.

**What the server can remove without it, today:** only what [3.3](#33-which-role-touches-which-table) lists for `bidcad_auth`: links, tickets, counters, mails, known browsers, everything of an AI connection, seats and action keys. It has the right for accounts too, but an account cannot go while a membership names it, and everybody has one. Drawings, records, files, memberships, workspaces, orders, agreed texts, sessions and the log it cannot remove.

**Who may close:** only the functions `close_account()` and `close_workspace()`, for the person who asks. The same migration takes back that `bidcad_auth` may change every column of `accounts`. A server program that somebody has taken over could still close in the names of others, because the database believes whom the program names. Then the drawings are there for 30 more days, and the daily mail to us says how many were closed.

## 6. Where drawings, history and files lie

```mermaid
flowchart TB
  tab["The browser<br/>makes records, packs versions"]
  server["Server program<br/>checks, never draws"]
  rows["Database<br/>drawings, recent records, lists"]
  disk["File store on our disk<br/>versions, blocks, pictures"]
  tab -->|"records and files"| server
  server --> rows
  server --> disk
  rows -->|"older records, packed"| disk
```

| What | Where | State |
|---|---|---|
| Name, holder, number of the newest record | Row in `drawings` | Table built |
| Recent steps | One row each in `drawing_ops`, as the browser sent them | Table built, writing designed |
| Older steps | Blocks, packed by the server into files; a row in `drawing_history` points to each | Table built, job designed |
| Versions | Files, packed by the browser; a row in `drawing_versions` points to each | Table built, writing designed |
| Pictures placed in a drawing, own fonts | Files, named by `version_files` | The same |

**Files.** All bytes go through a small part of our own, the file store ([ADR-0009 §3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good), in progress). Its first form is a folder on the machine. A file is named `t/<workspace>/<random>`. It counts only when it is whole, its SHA-256 is right and it is on the disk, and it is never written over. **There is no copy outside the machine** (R-95).

**Packing** (designed). A version is stored whole, or as what differs from an older one, so that the browser needs three files at most for any state. The server packs only the blocks of records: when the mark after them is there, or earlier when there are many rows. The values stand in [`history.json`](../../crates/server-core/history.json); the file is built, nothing works by it yet.

| Value | Now | Meaning |
|---|---:|---|
| `steps_kept` | 1,000 | Steps that stay one by one |
| `mark_every_steps` | 200 | Before them, one version this often, for good |
| `rows_mib_per_drawing` | 4 | From this many MiB of rows on, a drawing's records are packed |
| `rows_mib_per_account` | 8 | The same for all of one account. Nobody is stopped by it |
| `support_every_marks` | 5 | One mark in so many is a **support** that others differ from |
| `whole_every_supports` | 10 | One support in so many is stored whole |
| `whole_above_percent` | 50 | A difference larger than this share of the whole is not worth it |
| `whole_only_above_mb` | 100 | Larger drawings are always stored whole |
| `zstd_level` | 9 | Strength of the packing |

**How large.** The figures and what each rests on are in [storage-figures.md](storage-figures.md); they come from scripts and not from people, and the format they measured is not finished.

| What | Figure there |
|---|---|
| A drawing with its history, measured sessions | 0.13 MB to 4.0 MB |
| One person with 30 drawings, on assumed habits | 4 to 120 MB. No promise |
| Database rows of 1,000 people with 30 drawings each and 100 waiting records in each | 1.9 to 5.0 GB, worked out |

BidCad's share of the machine, and what happens when it gets full, are in [resources.md](resources.md#the-share-of-bidcad-on-the-server). Nobody has a quota.

## 7. How the database changes

- A change is **a new file** in `crates/server-core/migrations`. It only goes forwards. A file that was merged is never edited.
- `NNNN_name.sql` holds tables, indexes, policies and grants. `NNNN_<area>_rules.sql` holds functions that run with the rights of `bidcad_rules`, and nowhere else do such functions stand.
- They run as `bidcad_owner`. The running server never migrates. It is to compare at start what ran with what it brings, and to refuse a database that does not fit (in progress).
- Each area has its own numbers, so that several can work side by side:

| Numbers | Area | Task |
|---|---|---|
| 0001-0099 | Frame: all tables, walls, guards, `may`, `end_session`, what closes a pen | P15.2a |
| 0100-0199 | Accounts and mail | P15.3 |
| 0200-0299 | Drawings, pen, records, uploads, history | P15.5b |
| 0300-0399 | One place | P15.4 |
| 0400-0499 | Companies | P15.10 |
| 0500-0599 | Subscriptions | P15.11 |
| 0600-0699 | Connection of an AI | P15.8 |
| 0700-0799 | Server base | P15.2b |
| 0800-0899 | Deleting, and our own help | P15.20b |

- A file may use what stands in 0001-0099 and in its own area, nothing of another area. A new database runs the files by number; one that exists runs them as they arrive.
- A migration that corrects data switches row security off for itself and on again, so that it fails loudly instead of finding no rows.
- A delivery only adds; what is no longer needed is removed two deliveries later at the earliest, and a copy of the database is made before a change of structure ([ADR-0011 §4](../adr/0011-hosting.md#4-delivery), proposed).

### Before customers are on

- **From the first database with customers on, numbers simply go up from 1000.**
- **Deleting needs a function of its own.** Today the server can remove neither sessions, memberships, workspaces, subscriptions, orders, invitations, reminders, log lines nor agreed texts, and the guard on memberships refuses everybody. The migration of P15.20b brings `delete_what_is_due()`, changes that guard for closed workspaces, and lets the fields of an account be empty when it was emptied ([above](#deleting-an-account-or-a-company)).
- **An old login is leaned on** by the uploads it made. Their rows go first.
- What the law asks and the tables do not hold yet is listed at the end of [the README of the migrations](../../crates/server-core/migrations/README.md) (P15.5b, P15.11, P15.20b).
