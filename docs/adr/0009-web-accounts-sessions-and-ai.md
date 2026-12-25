# ADR-0009: BidCad on the web: accounts, one place at a time, saving, AI connection, companies and subscriptions

- **Status:** Accepted on 2026-12-24, after two security reviews of the same day: the first with 19 findings, the second with 7 more that had to be cured before building and 20 for while it is built (§9.5, §10).
- **Date:** 2026-12-24
- **Corrected on 2026-12-25** (P15.21a), where texts disagreed or something was open: words for seat, membership and subscription; mail service, unconfirmed accounts, change of password (§1); why a silent place is not asked (§2.4); bin and room of the rows (§3.6); English only (§5.1); states, `expired` orders and stopping (§7, §8.2). **Later the same day,** from the points that the documents on screens, operation and data left open: change of mail (§1), names for versions and what *Save* means (§3.2), downloading (§4.4), first purchase and buying more (§4.4, §7), a reason beside each refusal (§4.4), what the AI may make (§5.1), after paying stopped and an administrator without a seat (§6), leaving, closing and deleting (§6.1), new terms (§7), addresses of the pages (§8.1), a daily copy of the database (§8.7). **And from the documents on security and tests:** a new password for everybody after a leak (§1), who may remove what (§6.1), the fingerprint of a request (§8.2), the computer that builds (§9.2), finding 11 (§9.5), Trusted Types (§11).
- **Related:** [REGLAS.md](../../REGLAS.md) R-61 to R-95 (R-33 and D-14 are superseded) · [plan.md](../../plan.md) phase 15, §5.6, §5.7 · [the server, measured](../architecture/server-baseline.md) · [the plan of resources](../architecture/resources.md), approved by the owner, which decides where the two differ · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0004](0004-collaboration-model.md) · [ADR-0005](0005-crash-containment.md) · [ADR-0006](0006-local-runtime-and-ports.md)

Words used here with one meaning only:

| Word | Meaning |
|---|---|
| **Account** | One person, one mail address, one password. |
| **Place** | The browser profile in which an account is logged in. All its tabs are the same place. |
| **Session** | The server's record that an account is logged in at a place. At most one is live per account. |
| **Workspace** | What owns drawings: a person or a company. In the database: `tenant`. |
| **Seat** | What is bought for one person. A company gives its seats to its people; a single person has one too, their own. In R-70, R-77, R-80 and R-85 "place" means this seat. |
| **Membership** | That an account belongs to a workspace, with a role. |
| **Subscription** | What a workspace pays: seats, price, period. In R-62 and R-69 "membership" means this. |
| **Holder** | The person a drawing is with now. One, or none while it waits with the owner of the company. |
| **Pen** | The right of one tab to write one drawing. A session has at most one, and it goes silently to the tab that needs it. |
| **Record** | What is different in a drawing after one step, as a result and not as an order (§3.1). |
| **Version** | A whole drawing as it was after a step. A **mark** is one that stays for good (§3.6). |
| **New browser** | A browser in which this account has been used for less than 24 hours. Every other known one is a **usual** browser. |
| **AI client** | The program of the person that speaks MCP. BidCad ships none. |

## Context

- BidCad will be hosted and paid per person (R-62). One account works at one place only (R-63), logging in elsewhere asks first (R-67), nothing is lost when a place is closed (R-68), nobody reaches what belongs to another (R-64), an AI works only through the open session (R-69), a company keeps its drawings (R-70), the prices are fixed (R-71), and connecting an AI must be clear to somebody who is not technical (R-72). No AI inside the product (R-61).
- In a company the owner sees everything and everybody else only their own (R-76). Without a seat the owner only looks, and everybody else sees nothing of the inside (R-77, R-80). Whoever stops paying opens and downloads, nothing more (R-81). No refunds (R-75).
- After 12 hours without activity the account is logged out, with everything saved and in a large history (R-82). No codes and no confirmations by mail at login (R-83). Any number of drawings (R-84). No rate limit on the AI connection (R-87). Nothing happens twice (R-88). Security details are decided here, not asked (R-86).
- **The computer of the person does everything in 2D and 3D; the server never does (R-90).** BidCad runs on the company's own server, shared with 49 containers of other products (R-91): about 2 of 4 cores and 9 GB of memory to count on, 127 GB of free disk, and one reverse proxy that is already there. Disk runs out first.
- **The server is only an empty frame:** `apps/server`, `crates/server-core` and `crates/web-protocol` are there since 2026-12-24 and serve nothing yet (P15.2b). The tables, walls and guards of the database are written (P15.2a). `packages/api-client` does not exist. What exists and is reused:
  - The engine runs in the browser, one `Session` per tab, with no access to files of the computer (ADR-0002, `crates/engine/src/vfs.rs`). In a native build the same functions fall back to the real disk, so an engine on the server must never run commands sent by a client.
  - The recovery journal (`packages/engine-client/src/journal.ts`): committed command records plus a snapshot after 50 commands or 120 s.
  - An MCP server (`crates/mcp`) with 25 tools (3 more with a window), protocol revision 2025-06-18, made for one trusted person on their own computer.
  - `crates/mcp` and `crates/protocol` both depend on the engine, `mcp` on the renderers too. A server that uses them carries the whole engine with it (§8.5 says what is done about it).
- **The journal of today cannot be uploaded.** Read in the code on 2026-12-24:
  - It belongs to a tab (`bidcad-journal:page:/…`), not to an account or a drawing. On a shared computer the next person is offered the drawing of the one before.
  - A record (`Committed`, `crates/engine/src/track.rs`) does not say which drawing it changed.
  - Pasting does not carry the clipboard, and copying makes no record, so a paste that follows a snapshot cannot be replayed in a fresh engine. The options a command remembers (`LastUsed`) are not in the snapshot either.
  - UNDO asks for a full snapshot each time. On a large drawing a snapshot takes seconds ([performance.md](../performance.md)).
  - Write errors (storage full) are ignored, and nobody is told.
  - The state digest, the operation context and the handle ranges of ADR-0004 are not built.
- **What the first review says about the code is right**, checked on 2026-12-24:
  - `Session::replay` runs any command by its name (`crates/engine/src/track.rs:299` to 341). A record of today is an order, not data; that is why §3.1 has another kind.
  - `undo` with `control: none` or `one` empties the undo history (`crates/engine/src/cmd/edit.rs:180`, `undoctl.rs:158`). Not in the review: the history also ends by itself after 2,000 steps (`MAX_UNDO`, `undoctl.rs:9`), so a busy AI pushes the person's own steps out of it.
  - LISP at start is never read from the folder of a drawing (`crates/engine/src/lisp/startup.rs`). In the browser it is not read at all: only a test calls `set_lisp_support_dir`.
  - The opener policy is `same-origin` for every page (`apps/web/vite.config.ts:30`).
- Facts about the outside, looked up on 2026-12-24 (links under References):
  - **MCP, revision 2026-07-28**, is the newest. It has no handshake and no protocol session; every request stands alone. Servers must check `Origin` and answer 403. Dynamic client registration is deprecated in favour of **client ID metadata documents**. Authorization is OAuth 2.1 with protected resource metadata (RFC 9728), resource indicators (RFC 8707) and PKCE. The host of the redirect address must be shown to the person. It does not require tokens tied to a key of the client (RFC 9449), so we cannot count on them.
  - `rmcp` 3.17.0 implements 2026-07-28 and stays compatible with 2025-11-25 and older. Whether it checks `Origin` by itself was not confirmed by the review; we switch the check on and test it (§5.4).
  - Rotation finds a stolen refresh token only when one of the two copies shows an **invalidated** one (RFC 9700 §4.14.2).
  - **Device Bound Session Credentials** exist only in browsers built on Chromium, on Windows and macOS, and fall back silently without a hardware key.
  - **WebCrypto** keys marked non-extractable cannot be read by scripts. The specification promises nothing about how the browser stores them on disk.
  - **IndexedDB** may report a write as done before it is on the disk, unless `durability: "strict"` is asked for.
  - A page with opener policy `same-origin` that is opened in a small window by another website loses its link to that website.
  - Browsers may freeze a hidden tab that uses much processor time (after five minutes hidden, in energy saver). They slow down its timers sooner.
  - **PostgreSQL**: superusers, roles with `BYPASSRLS` and foreign key checks ignore row security, table owners too unless it is forced. Policies run with the rights of the caller, except inside a `security definer` function. `FOR SHARE` needs the right to update. An insert that meets the same unique value in a transaction still running waits for its end.
  - Passwords without a second factor: at least 15 characters, no composition rules, no forced renewal, a list of forbidden passwords. Mail is not accepted as a second factor (NIST SP 800-63B-4).

## Decision

### 0. Values that can still change, and the one place of each

| Value | Now | The one place |
|---|---|---|
| Who may look, edit and use | R-76, R-80, R-81, five lines | `crates/server-core/permissions.json` (§4.4) |
| Without activity until logged out; without contact until read only | 12 hours, one value for both | `BIDCAD_IDLE_HOURS` |
| A browser counts as new for | 24 hours | `BIDCAD_NEW_BROWSER_HOURS` |
| After a failed payment until read only | 7 days | `BIDCAD_PAYMENT_GRACE_DAYS` |
| Before a seat may go to a different person again | 30 days | `BIDCAD_SEAT_DAYS` |
| Prices | R-71 | `crates/server-core/prices.json` (§7) |
| Steps kept one by one (1,000), distance of the versions that stay (200), when rows are packed and how | §3.6; the packing comes from P15.23a | `crates/server-core/history.json` |
| From when on high use is told **to us** | §3.6 | `BIDCAD_NOTICE_GB` |
| BidCad's share of the server | 3 GB of memory, 1.5 cores, 40 GB of disk (§8.6) | the limits of its service, and `BIDCAD_DISK_GB` |

The server refuses to start with a value outside its sensible range. A slip of the finger in the number of steps would otherwise delete history for good.

### 1. Accounts

**Password.** 15 to 128 characters, spaces and any script allowed, normalised to NFC. No composition rules and no renewal. The page proposes four random words, and pasting is allowed. Refused: entries of a local list of common passwords (its origin cleared under ADR-0003), the person's own mail or name, and passwords known to have been stolen. For the last, the server asks a public list that costs nothing and sends it only the first five characters of a hash; if it does not answer, the local list alone decides. Reason: without a second factor the password is the only lock. Length holds against guessing, the list against passwords used elsewhere too.

**Hash.** Argon2id, 64 MiB, 3 passes, 1 lane, 16-byte salt, 32-byte output, stored as a PHC string, made again at login when the parameters have changed. At most 2 run at once, and **one of the two is kept** for known browsers of accounts that have a seat or a company of their own. Each kind has its own line of 16 waiting. In both an account stands only once, and in the line for unknown browsers a network too. Beyond that the answer is 503, and the page tries again. Reason: above the OWASP minimum with a fixed ceiling of 128 MiB, and neither a flood of strangers nor one free account can shut out the customers.

**Mail** is used for three things only: confirming the account, recovering the password, and notices (an invitation is a notice with a link). It goes out by ordinary encrypted SMTP **through a mail service that costs nothing** (R-97), never from a mail server of our own, because it is uncertain whether such mails arrive. Which mails never wait, the limit of a day and the DNS records: [ADR-0011 §6](0011-hosting.md#6-mail). It is written to `mail_outbox` in the same transaction as what caused it, and sent by a job with retries, so a mail service that fails never fails a request. Nothing in the daily login waits for a mail (R-83).

**Links in mails** follow one rule:

- 256 random bits, only the SHA-256 is stored, used once.
- Carried behind `#`, so they reach no server log and no referrer.
- They open a page with a button. Only the button uses them, so a mail scanner that opens links does no harm.
- Lifetimes: confirmation 24 h, recovery 30 min, invitation 7 days, undo of a mail change 7 days. **Those of recovery count from the moment the mail is sent**, not from the moment it was asked for: the job that sends it writes the end of the link in the same step. So a mail that had to be tried again does not arrive dead.
- Each carries the **`epoch`** of the account, a number. Recovery, a new password and the undo of a mail change raise it. Every link, login ticket, sign-in code of an AI and known browser with an older number is dead. So nothing a thief prepared survives the recovery.

**An account that is not confirmed** can do one thing: ask for a new link, as often as the limits for mail below allow. After the right password it sees only that page, and no session begins. If it is still not confirmed 30 days after signing up, it is deleted together with its empty workspace (§6.1), and the address is free again.

**Same answer for all.** Signing up with a known address, recovering an unknown one and logging in with either wrong value give the same body, and the same work is done (a hash against a dummy). The mail says what happened, the screen does not.

**Recovery** sets a new password, raises the epoch, ends the live session at once (§2.3) and revokes the AI connection. It then goes through the normal login. The browser in which it was done is the one known browser from then on, and not a new one.

**Change of password** asks for the current one, keeps the present session, raises the epoch, revokes the AI connection and sends a notice. **The browser in which it is done stays a usual one:** it gets the new number in the same transaction. Every other known browser is unknown from then on and no longer usual. There is no other session to close, because an account has only one; logins that were waiting are dead with the old number.

**When the hashes of passwords got out,** everybody has to choose a new one. The emergency command (`bidcad-server end-all-sessions --new-passwords`, ADR-0011 §9) writes a mark on every account (`new_password_since`). From then on the old password alone opens nothing:

- **In a usual browser** the page asks for a new password right after the old one, and it has to be another one. Then the login goes on.
- **In every other browser** only *Forgot password* leads on. Whoever has the hashes may have worked out the old password, so it proves nothing there.

The new password takes the mark away and raises the epoch like any other. **The command, with or without the option, also makes every open link in a mail void,** those for confirming and for recovery: they are marked as used, and mails that hold one and still wait are given up, so that sending cannot give the link new time. Two kinds stay: the link that undoes a change of the mail address, because it only helps the person it was sent to; and invitations, because they work only with the confirmed address they were written to. Tests: `marked_account_needs_a_new_password`, `old_password_opens_nothing_at_an_unknown_browser`, `no_open_link_survives_the_command`.

**Change of mail** asks for the password and a usual browser. The new address counts after it is confirmed, by a link of 24 hours that goes there. The old address gets a notice with a link that brings it back, ends every session and starts recovery. This link lives its 7 days whatever changes later, and **using one kills every younger one**: otherwise a thief who changed the address twice could undo the undo. Whoever belongs to a company is shown to its owner in the log with it (§6). (In the first version since 2026-12-25; before, §11 left it out.)

**Guessing.** Failures are counted, accounts are never locked:

| Counter | Budget |
|---|---|
| A known browser (cookie `__Host-known`, a row in `known_browsers`) | 10 failures, counted for this browser alone |
| All unknown browsers together, per account | 10 an hour, 50 a day |
| Per network over all accounts: IPv4 address or IPv6 /64; IPv6 /48 | 50 failures an hour; 250 |
| Signing up, per network; mails for recovery and new confirmation links together, per account | 5 an hour; 3 an hour |

When a budget is used up, the server **stops checking passwords** for that counter: "Too many tries from browsers we do not know. Log in where you usually work, or choose *Forgot password*." So a stranger who fails on purpose costs the owner nothing at their usual browser, and one recovery at a new one.

**A login from a browser that is not known** is let in with the right password (R-83). What protects the person costs nothing and adds no screen:

1. A mail, and a line in BidCad at the usual place: "New login: Firefox on Windows, 24 December 14:05. [It was not me]". Information only.
2. *A new browser is slow with much.* In 24 hours the first 30 different drawings open at full speed, each further one waits its turn, one a minute. This is counted **for the account over all its new browsers together** (`new_browser_opens`), on every route that hands out content, so deleting the cookies gains nothing. A normal person does not notice; a thief needs hours for what would take minutes.
3. *A new browser cannot take over the account.* Changing password or mail, buying more (not the first purchase, §4.4), handing over drawings, roles, invitations, leaving, closing a company and deleting the account need a browser that is not new. Whoever really has a new computer uses *Forgot password*, which makes it a usual one. The browser in which the account was confirmed counts as usual from the start.
4. ***It was not me*** works only against a browser that is **younger** than the one it is pressed in. It ends that attempt or that session at once, strikes that browser out, refuses every browser younger than its own for 24 hours, and opens the change of password. In the mail it leads to recovery. So a thief inside cannot use it against the owner.

**Place for the second factor.** Login is a row that moves through stages: `password → factor → place → session`. Today `factor` is skipped. Later one table and one stage are added (an authenticator app without cost, or passkeys: P15.17, only when the owner asks); routes, sessions and screens stay.

### 2. One place at a time

**The guarantee is in the database**, not in the code of a route:

```sql
create unique index one_live_session on sessions (account_id) where ended_at is null;
```

#### 2.1 What ties a session to one computer

1. **Cookie** `__Host-session`: 256 random bits, `HttpOnly; Secure; SameSite=Strict; Path=/`. Only its hash is stored. `Strict` works because the server never renders by cookie: the page loads first and then calls the API itself, also after a link from a mail or an AI client.
2. **Key**: at login the page makes an ECDSA P-256 pair with WebCrypto, not extractable, kept in IndexedDB. The server stores the public half with the session.
3. **Proof**: `chain` is a value from the server that is used once. For each proof the page draws a random number, writes `chain` and number with `durability: "strict"`, and only then signs `"bidcad-place-v2" | origin | session | chain | number | request` and sends it. The server answers with the next `chain` and a **place pass**: an HMAC token with session, account and expiry (5 minutes), kept only in memory.
4. **Every API call needs** cookie and pass (header `X-Place-Pass`), both of the same live session, and must come from a network that made a proof. The header also stops cross-site requests.
5. **The socket of a tab opens with a proof**, not with a pass, and the pen (§3.3) is handed out over the socket only.
6. **Allow**, **Go on** and other single clicks that open something (§4.4, `key`) are sent with a proof whose `request` is the hash of method, path and body. Cookie and pass alone cannot press them.

One tab at a time makes the proof (Web Lock `place-proof`), one minute before the pass ends, and gives pass and `chain` to the others through a `BroadcastChannel`.

**What the server does with a proof**, with the row of the session locked (`for no key update`, §3.3). The signature is checked first; without a right one nothing else is looked at, so a stolen cookie alone cannot end a session. It keeps the last 8 pairs of `chain` and number, as hashes:

| It gets | It does |
|---|---|
| The current `chain` | Accepts it and stores the pair. The next `chain` is computed from the pair (HMAC with a secret of the server). |
| The newest stored pair again | The same answer again. A lost answer, a late duplicate or a power cut does no harm. |
| An older stored pair | "Old", and nothing else. The page reads its storage again. |
| **A used `chain` with another number**, or a `chain` it does not know | Two copies are at work: the session ends at once, and the person is told why. |

*A patient copy:* it sends `c1` with its own number and keeps the answer. The original draws a number of its own for `c1`. Whoever comes second shows a used `chain` with another number, and both are out, at the latest when the original makes its next proof, 4 minutes later. Waiting does not help the copy, because the number, not the order of use, gives it away. In a browser that ignores `strict` a power cut can end an honest session; the work is in the journal.

**One network.** A session remembers up to three networks (IPv4 address, IPv6 /64) that made a proof; a fourth pushes out the oldest and closes its sockets. A request from another network gets 401 `prove_again`; the page proves and repeats it by itself. The person notices nothing when they change from cable to telephone or have IPv4 and IPv6 side by side. Three and not one, because some networks send each connection out by another address.

What it achieves, stated honestly:

| Case | Result |
|---|---|
| Cookie copied (extension, log, backup) | Useless: no key, no pass. |
| Cookie and pass copied together | From another network: nothing. From the same one: reading until the pass ends, 5 minutes at most. No socket, no pen, no *Allow*. |
| A foreign script running in our page | Cannot copy the cookie or the key, but acts as the person while the page is open. Defence is the content security policy (§9.2). |
| Whole browser profile copied and used **at the same time** | Found at the next proof of the second one; both are out. |
| Whole profile copied and used **in turns** | Not prevented. The next proof of the original finds out and ends it. |
| Remote desktop, or people sitting down one after another | Not prevented and not detectable. It is still one place and one person at a time. |
| A program in the customer's browser that signs for other computers | Not prevented by any web page. It is counted (§3.3). |
| Malicious software on the computer | Not prevented by any web page. |

Hardware-bound sessions (DBSC) are not in the first version. The column `sessions.binding` leaves room.

#### 2.2 Logging in when the account is open elsewhere

1. `POST /auth/login` with mail, password and the new public key. If a session is live and present, the answer is `open_elsewhere` with **browser, system, since when and last seen**, a render under way there (§2.3), plus a one-use ticket (5 minutes, tied to that public key). **No cookie is set.** Nobody without the right password learns any of this.
2. The other place receives `place.asked` and shows "Someone is logging in to your account from Firefox on Windows", with *It was not me* (§1). It also sends its pending work at once.
3. **Cancel** deletes the ticket. Nothing else changed.
4. **Confirm** is one transaction:

```sql
select 1 from accounts where id = $account for no key update;   -- the second confirm waits here (§3.3)
-- the live session must still be the one the person was shown, else: 409 with what is open now
select bidcad.end_session($old, 'taken_over');              -- session, AI, pen and uploads in one step
insert into sessions (...);
update login_tickets set used_at = now() where id = $ticket;
insert into audit_log (...);
```

The person reads, without technical words:

> **Your account is open somewhere else**
> Firefox on Windows, since 9:12, last seen at 14:03.
> You can only work in one place at a time. If you go on here, BidCad closes there. Everything is saved.
> **[Go on here]** [Cancel]

And at the place that was closed:

> **BidCad was closed here**
> Your account was opened in Firefox on Windows at 14:05. All your work is saved.
> **[Log in here again]** [It was not me]

While something is still on its way, the third sentence is instead: "Your last work is still being saved. Please leave this page open." If it could not be sent: "Some of your last work is still on this computer. Log in here again to bring it back."

The account page lists the places of the last 30 days. Many changes in one day are shown there and written to the log; they do not block anybody.

**Two confirms at the same moment:** the lock puts them in order. The second one finds another session than the one it was shown, gets 409 with the new state, and the person must confirm again. Nobody is thrown out by a click that meant someone else.

#### 2.3 How a session ends

Every end goes through one function, `end_session(session, reason)`. It ends the session, stops the AI, closes the pen and limits the uploads, or does nothing at all.

| Reason | Work on its way |
|---|---|
| Taken over, logged out, 12 hours without activity, seat taken back, role changed | **5 seconds** to append to the drawing it held, and 10 minutes to finish one last upload as a **separate version** (§3.3) |
| Password recovered, *It was not me*, two copies found, all sessions ended by us | **Nothing more is accepted.** Whoever sits there may be a thief. The honest rest is in the sealed journal and comes back as a separate version |

| From the commit on | |
|---|---|
| Read, open, list, AI, pen | Refused at once: 401 `place_ended`. |
| Screen | `place.ended` with browser, system and time. The drawing is taken off the screen; the page says who took over and that everything was saved, or what is still on its way. |

A place that is not reachable learns it at its next contact. Until then its screen still shows the drawing, but it can write nothing.

**A render, video or export that is under way there:**

| End | What happens to it |
|---|---|
| Taken over | The question of §2.2 has one line more: "A video is being made there, 240 of 900 pictures. It goes on there, and the file stays on that computer." **It finishes.** The engine of that tab takes no other order, and jobs waiting in line do not begin; the screen shows progress, *Stop* and at the end the file. It needs nothing from the server. Then the tab drops the drawing |
| Logged out by hand | The page asks first: wait, or stop it |
| 12 hours without activity | A job that counts keeps the account open while it advances (§2.4). One that does not count **finishes** as after a take-over, and its file is kept (§3.5). One that hangs is stopped |
| Subscription ended (the session goes on, read only) | The one under way finishes, no other starts |
| Seat taken back, role changed, left the company, password recovered, *It was not me*, two copies | Stopped at once, the unfinished file is deleted, and finished ones as §3.5 says. Cameras, lights and settings are in the project, so whoever may can make it again |

Whoever wanted to share an account this way gains one render for each take-over, and loses the place each time. We accept that; hours of honest work are worth more.

#### 2.4 Presence, and 12 hours without activity

- The server pings each socket every 20 s. The browser answers by itself, so a slowed-down tab still counts as present. A session is **present** while a socket answered, or a request came, within the last **2 minutes**.
- A login finding a session that is live but **not present** does not ask. It ends the old session in the same transaction and says "BidCad was still open in … until 14:05; work not sent there comes back when that computer connects".
  **Why this is not against R-67:** the rule is about an account that is open elsewhere. A place that has been silent for 2 minutes cannot be reached: it is closed, asleep or without network. Waiting for it would lock the person out of their own account. Nothing is lost by it: its work lies in its sealed journal and comes back as a separate version (§3.4), also when somebody was drawing there without network. And whoever logs in is told when that place was last seen.
- Without any login, a laptop that wakes up goes on where it was.
- **Activity** is the person's hand (mouse, keyboard or touch in any tab) and a render, video or export that is still running, so that nobody loses a long one overnight. A job counts, whoever started it, only if it **began within 12 hours after the last touch of the person's hand**. Later ones run but do not keep the account open; the one under way at the end always finishes as after a take-over (§2.3), and its file is kept (§3.5). An open tab, a ping or a call of an AI does not count. So neither an endless loop nor one render after the other keeps an account open for ever.
- **How the tab proves it:** with the proof it sends every four minutes anyway (§2.1). It carries the time of the last touch and, for a job under way, its number, its kind, the parts done and the parts in all (tiles, pictures, pages). The server notes itself when it first heard of that number (`began_at`), and counts the job only when **more parts of it are done than the last time**; a new number starts from zero. So one that hangs ends 12 hours after its last part, and a slow one has 12 hours for each. A changed client can invent both numbers and gains a session that stays open in its one place, nothing else. If the browser puts a hidden tab to sleep, the job stands still with it; the page says so before a long one starts (P15.24).
- After **12 hours** without activity the page sends everything, makes a version and logs out; the server ends the session by itself if the page is gone. The person reads: "BidCad was closed after 12 hours without use. Everything is saved. **[Log in]**". There is no "stay logged in" for longer (R-82).

A private window, another profile or another browser is another place, as R-63 says.

### 3. No lost work

**Decision: after every step the browser sends what is different in the drawing now. The server keeps these records in order and never looks into them.** A record is a result and not an order, so opening a drawing executes nothing that somebody wrote down. Whole versions made by the browser keep the way to any state short. This is the storage half of ADR-0004 without its hub, and live co-editing can be added on the same tables.

#### 3.1 Records and versions (P15.5a)

1. **A record holds the result of a step:** the objects and tables that are different, as they are afterwards. Whoever applies it needs the drawing from before and nothing else: no clipboard, file, option, selection or undo step, and no BidCad that still behaves as it did.
2. **A step is what one undo takes back.** One command of the person, or one call of an AI with everything it did, gives one record for each drawing it changed. A group that the person opened with UNDO BEgin is sent as it goes: its commands are records with the same step number, and the history shows one step. Nothing waits for the end of a group.
3. **Undo and redo are ordinary records.** They hold what is there afterwards and are steps of their own, so the history only grows forward.
4. **The head** names the format, the drawing, the place in the row, the step, the command (a name for the list; nothing runs it) and a 64-bit digest of the drawing before and after. A record fits only the drawing whose digest is its `before`, and what comes out must have its `after`. The digest finds mistakes. It proves nothing about honesty, because the sender makes it (§3.7).
5. **A version is the whole drawing in the same exact format**, like a record that starts from nothing. DXF would not do: it does not give back the same drawing bit by bit. DXF is what a person downloads (§4.4).
6. **A `snapshot` record** has a head and no body: the version after the step stands for it. It is used for a step above 256 KiB and for one that brings a file along (a placed picture, a font). The engine marks the first kind. The second only the browser can know, because the drawing holds just the name of the file: it makes a version when a file was put in since the last one. The head is a small object of its own beside the body, which the server keeps as text and never parses: format, drawing, `seq`, step, kind, command, label, before, after, snapshot. The server checks that the format is known, `seq` is the last one plus 1, the step is the last one or the next, and `before` is the last `after`.
7. **Every format that was ever released stays readable for ever**, because marks (§3.6) stay for good. Each has its reader, unknown fields are refused, and the formula of the digest belongs to the number of the format. The gate opens sample files of all of them. A release can read a new format before any release writes it, and a drawing changes to it with a whole version. Old builds of the engine are not needed for anything.
8. **Proof for every command:** the registry walk (`crates/engine/tests/all/registry_walk.rs`) runs the documented examples of all commands. Each record is applied in a fresh engine to the drawing from before, and the two drawings must be equal. A command that changes something without a record fails the test.

P15.5a describes the format itself in `docs/architecture/drawing-records.md`.

#### 3.2 What is saved, when, and where

Nobody has to press save (R-82).

| Moment | What happens |
|---|---|
| Command committed | Its record goes into the journal of this drawing in the browser, sealed (§3.5). Shown as "Saving". |
| At most 1 s later | Batch to the server. "Saved" only when the server has it on the disk (§3.6). |
| A `snapshot` record | The version after it is uploaded, and **record and version enter together, in one transaction**. So the log on the server never holds a record that cannot be opened. Later records wait behind it, and until then the page says "Saving". |
| Every 200th step | A version that stays for good (§3.6). |
| 4 MiB of records since the last version | A version in between, at the next pause of 5 s. An AI makes no pauses, so there it is made between two calls. |
| Closing a drawing, logging out | A version. |
| Before the first change by an AI, in each drawing and each time it was activated | A version `before_ai`. The change waits until the server has confirmed it. |
| Page hidden or closed | The last small batch with `fetch` and `keepalive` (browsers allow 64 KiB). The rest is in the sealed journal. |
| Storage of the browser full or blocked | A visible warning, and batches are sent without waiting. Never silent. |

**What the old words of the file menu mean, when everything is saved anyway:**

| Word | What it does |
|---|---|
| **New** | Makes a drawing on the server at once, and its list shows it |
| **Add a file** | The browser reads the file, makes a drawing of it (`drawings.create`) and sends it as its first version. The server never sees the file as it was |
| **Save** | Sends what is still waiting. If the person gives a name, the state of now becomes a **version with a name** (`versions.name`), which stays as long as the drawing (§3.6) |
| **Save as** | Makes a second drawing with the state of now, in the same way as *Add a file*. The history stays with the first |
| **"Save changes?"** | Is asked only while something could not be sent |

A version is **packed by the browser** and sent as the difference to an older one (§3.6). Files that a drawing only names (placed pictures, fonts of the person) belong to the **version** that uses them (`version_files`), each stored once per drawing. No version is made right after opening, because nothing has changed.

A half-finished command is not a record. When a place is closed in the middle of one, the browser first ends it as Enter would if that step accepts Enter, and otherwise cancels it. What the person had confirmed stays.

#### 3.3 One pen, and nobody writes late

**Any number of drawings can be open, in any number of tabs (R-84).** What exists once per session is the pen:

```sql
create unique index one_pen_per_session on drawing_leases (session_id) where state = 'open';
```

- **It follows the work without being seen.** A tab that has something to send asks for the pen over its socket and gets it; the drawing that had it finishes its last batch in its 5 seconds. Nobody has to click, and drawing never waits for it, because records are first written in the browser. A drawing in the background simply has no pen, and nothing to send.
- Each pen carries a random number that only this tab gets. Appending needs it. So cookie and pass alone cannot write.
- When a drawing without the pen is brought to the front and has grown meanwhile (another tab, the owner of the company), the tab loads the new state by itself. If it still had unsent work, §3.4 applies.
- **Two persons** can meet in one drawing: its holder and the owner of the company. The second one sees "{name} is working on this drawing" and looks on. The pen is free when the other goes on to another drawing, closes this one, or is not present for 2 minutes.

**Why ten people do not get far with one session.** Ten computers that were given cookie and pass can write nothing: a pen needs a socket, and a socket needs the key that never leaves the first browser. From another network they cannot even read. What stays is a program inside the first browser that signs for the others. For the server it looks like one very busy person, and we do not pretend otherwise. But every record has a session and a time, so once a day a query lists accounts that changed three or more drawings in the same minute again and again. No single person does that. The list goes to us; nothing is blocked by itself, and the person is asked. A tie to a single network address, as the first review proposed, was made milder (three networks, §2.1), because it would not stop that program either and would disturb honest people.

**Content is written through three functions of the database and nowhere else** (§4.1): `append`, `begin_upload`, `finish_upload`. The server's own role has no right to insert records, versions or files. A route that forgets the check cannot write.

```sql
-- the core of append(); it runs with the rights of its own role, not of the caller
perform 1 from drawing_leases
  where tenant_id = tenant() and drawing_id = d and session_id = session() and pen_hash = sha256(pen)
    and (state = 'open' or (state = 'closing' and clock_timestamp() < closes_at))
  for share;                                        -- waits for an end that is under way, then looks again
if not found then return null; end if;              -- too late: nothing is written
update drawings set head_seq = head_seq + n, head_step = last_step, head_digest = last_after
  where tenant_id = tenant() and id = d and deleted_at is null and head_seq = base
    and head_digest = first_before and first_step in (head_step, head_step + 1) returning head_seq into head;
if not found then return null; end if;              -- somebody else wrote in between, or it does not follow
insert into drawing_ops ...;                        -- (journal, position) is unique: the same batch twice counts once
```

- **The server reads the head of a record and nothing else** (§3.1): this drawing, a known format, the next place in the row, the same step or the next one, and `before` equal to the last `after`. Command and label have a greatest length and are shown as text. Who did it comes from the session, and whether an AI did it from the calls the server passed on, never from the record.
- **An upload is allowed at its start and judged at its end.** `begin_upload` checks the pen and gives a ticket for this one upload. The bytes alone change nothing. `finish_upload` looks again: is the pen still held, it becomes the next version; is it not, it becomes a **separate version** that nobody opens by accident (if the drawing was handed over meanwhile, one for the owner of the company alone); is the time of §2.3 over or the session ended for safety, it is refused and the bytes are deleted. So a slow upload cannot decide what the next person sees, and a take-over in the middle of a large snapshot loses nothing.
- `take_pen` locks the rows of payment, session, membership and seat before it gives the pen, and the drawing after it, so nobody gets one for a payment, a session, a seat or a drawing that was gone a moment before. (Payment and drawing were missing here until 2026-12-25.)
- Whatever changes the right to write (seat, role, holder, subscription no longer paid, the bin) closes the pen in the same transaction, with the times of §2.3; the bin at once, without the 5 seconds. An open pen is therefore always a rightful one.
- All transactions lock in one order: action key, company, payment (order, then subscription), account, session, membership, AI connection, sign-in request, invitation, seat, pen, upload, drawing. `close_pens` therefore always comes before the drawing.
- Whoever changes people or seats, writes or withdraws an invitation, or passes a drawing on, calls `lock_people` first, with everybody concerned (for an invitation that is the person who acts, whom the function adds by itself): it locks their accounts, sessions and memberships. Then `end_session`, if there is one to end, then the change. (Until 2026-12-25 the session ended first; that stood against the person's own work, which goes from the session to the pen.) Whoever puts seats in calls `lock_order` before it. The guards of §6 look at memberships while they hold a seat or an invitation, so without it two such changes can stand against each other. A forgotten call or the wrong order is refused every time (55000).
- **Never `for update` on a row that foreign keys point to** (accounts, sessions, drawings and most others), always `for no key update`. An insert needs a key lock on the rows it names, so a login that held the account `for update` and waited for the pen stood against a save that held the pen and waited for the account.

#### 3.4 Work that comes back late

An open tab without network goes on drawing for up to **12 hours after its last contact**; everything stays in the sealed journal. Then it only shows the drawing: "Connect to the internet to go on. Your work is kept." When it connects again:

1. Is the account logged in here, and may it still edit that drawing? If not, nothing is sent.
2. Is the session that made the work still the live one, and the head the one it started from? Then it is appended as if nothing had happened.
3. In every other case the browser uploads the result as a **separate version**, "Work from Firefox on Linux, 24 December 14:05". It never touches the newer drawing. The person sees a notice with *Open* and *Use this one*; using it makes a new version on top and deletes nothing.

So whoever logs in for a minute, draws all day without network and comes back after somebody else used the account finds their work as a separate version. Such versions are counted on the account page. A changed client can ignore the 12 hours; its work still arrives as a separate version, or not at all.

Starting BidCad without network is not in the first version. The sealed work waits.

#### 3.5 What stays on a shared computer

- All local data is kept per account and workspace: journals, recent list, file handles, own fonts, picture history. Today all of it is common to the browser.
- Journal entries are sealed with AES-GCM. At login the server gives one key per account **and** workspace (derived from a secret of the server and `vault_salt` of the account, not stored; two such secrets can be valid at a time, [ADR-0011 §7](0011-hosting.md#7-secrets)), imported as non-extractable. An entry says which of the two sealed it; at login the page seals again with the newer one whatever the older one had sealed. From it the browser derives **a key of its own for each journal**. Each entry has a random 96-bit nonce, and account, workspace, drawing, journal and position are authenticated with it. An entry that was moved to another drawing or another position does not open, and nothing after it is used.
- **Logging out** first sends everything, then deletes the data and the key of the account. If something could not be sent, the page says so and offers to wait or to download the drawing. If the person logs out anyway, only the sealed rest stays, readable again after the same account logs in here.
- **Finished files** (renders, videos, exports) are sealed in pieces in the same way, with a key from the same source. Logging out, the 12 hours and a take-over do not delete them: they are there again after the next login of this account in this browser, and whoever logs out by hand is told about them. A tab that finishes a job after a take-over keeps the key in memory until the file is sealed. They go when they are saved or deleted, or when the right to that workspace ended. They never take the room of the journal: with less than 1 GB left of what the browser allows, the next job waits, and person and AI read "Please save the finished files first".
- When the place was closed from elsewhere the same happens as soon as the page learns it, or at its next start.
- The unsealed journal of today is not imported on the hosted address. Nobody has one there.

This protects against the next person at the same browser. It does not protect against someone who copied the disk while the person was logged in, and nobody can stop the owner of a computer from deleting what is on it.

#### 3.6 The history: the last 1,000 steps one by one, before them every 200th for good

What is kept was decided with the plan of resources. This section says how.

| Kept | How long |
|---|---|
| Each of the last 1,000 steps | 1,000 to 1,199 of them, because they go 200 at a time |
| The state at the start, and the version after every 200th step (a **mark**) | As long as the drawing. Never thinned out |
| Separate versions, `before_ai`, the version at a hand-over (§6), a version somebody gave a name (§3.2) | As long as the drawing |
| The newest version | Until there is a newer one |
| Versions in between (closing, `snapshot` records, 4 MiB of records) | Until their step is no longer among the last 1,000 |
| Deleted drawings | 30 days in the bin. After that nobody can bring them back, and the bytes are deleted up to 30 days later (§10, S1; the privacy text promises the same) |

- **Steps are numbered per drawing**, across days, openings and computers.
- **Going back:** the history page lists the steps with time, person or AI, and command. The arrows go one step at a time, and further back from mark to mark. *Use this one* makes a new step on top, an ordinary record, and deletes nothing. When a drawing was opened again and Undo has nothing left, the same key opens the history at the step before.
- `before_ai` stays because a busy AI passes 1,000 steps quickly, and that version is what we promise (§5.7).

**The browser makes the mark** after the 200th step and before the next one, so it is exactly that state. Packing and sending go on beside the drawing. An AI waits for this one moment. Nothing depends on the mark being in time: **steps are removed for good only when the marks that take their place are there and checked.** If one is missing (crash, closed tab), the next browser that opens the drawing makes it from the version before and the records (§3.7). If P15.23a finds that writing a huge drawing holds people up, all marks are made this second way.

**A version is stored as a difference**, made by zstd with an older state as reference. So that the way back stays short, there are three ranks:

| Rank | Which | Difference to |
|---|---|---|
| **Whole** | The start, the version at a hand-over, and in between every so many supports | nothing |
| **Support** | Every so many marks | the last whole one |
| **All others** | The other marks, and every version in between | the last support, or the whole one after it |

- Whatever state somebody wants, after 200 steps or after 200,000: the browser loads **at most three files** for a version, and the records after it, those of 199 steps at most.
- A difference above half the size of the whole one is not worth it. The version is stored whole, and a mark then becomes the new starting point. So opening never loads more than twice the size of one whole version.
- Only the start, marks and versions at a hand-over may be leaned on, because they are never deleted. After a hand-over nothing leans on anything from before it. `finish_upload` checks the rank and that the reference belongs to the same drawing, and a foreign key prevents deleting a reference.

The values stand in one file. Server and browser read the same one, and a test refuses an empty value once P15.5b is built:

```json
{ "steps_kept": 1000, "mark_every_steps": 200,
  "rows_mib_per_drawing": 4, "rows_mib_per_account": 8,
  "support_every_marks": 5, "whole_every_supports": 10, "whole_above_percent": 50,
  "whole_only_above_mb": 100, "zstd_level": 9 }
```

The values of packing were measured by **P15.23a** with real steps on small and huge drawings. The 1,000 and the 200 are the owner's. The packer is a small module of its own in the browser, because the one that browsers have built in takes no reference; P15.23a names the library, under ADR-0003.

**The customer's computer packs, the server checks without unpacking.** With each upload the browser names the reference, both sizes (packed and unpacked), both digests (SHA-256) and the digest of the drawing (§3.1).

| The server checks | How | Against |
|---|---|---|
| What arrived | Counts and hashes it while it passes through; stops at the first byte too many | Files cut or changed on the way |
| The size after unpacking | It must stand in the head of the file, be the one that was named, and be at most 256 MB, which is what the engine takes for one file on the web (`vfs.rs:27`). The memory that unpacking asks for (its window) stands there too: at most 128 MB | Versions that no browser can open |
| Reference and rank | As above | Long chains, files of another drawing |

There is no limit on the ratio itself: a drawing with thousands of equal parts packs extremely well and is honest. **A small file that unpacks into a huge one** does no harm, because everybody who unpacks stops hard at the named size. What the server does not know at this point is whether the content is right. Therefore:

1. The browser unpacks its own work once before sending and compares.
2. Whoever opens it compares the digest. If it is wrong, the last good version opens with its records (§3.7). A changed client can only spoil drawings it may write in anyway.
3. **Before steps are removed for good**, the server unpacks the mark that takes their place once, in pieces, one at a time, and compares the SHA-256. If it is wrong, the steps stay and we are told. That handles bytes and reads no drawing (R-90). Drawings above 100 MB are always stored whole, so it needs at most 300 MB of memory.

**A file is there only when it is on the disk.** All bytes go through **`FileStore`, a small interface of our own** (put in parts, read in parts, size, delete, list), never through a path. The first version has one implementation, the folder on the machine: written beside its place, forced to the disk, renamed, and the folder forced to the disk too. A storage outside is a second implementation later (R-95). The library `object_store` 0.14.3 was planned for this and is not used: it brings in a library that nobody maintains any more (RUSTSEC-2026-0543), and its local storage does not force files to the disk unless told to. Only then does `finish_upload` answer, the page say "Saved", a mark count as there, and a row go. Before rows are removed, the block is read again and compared with them. Otherwise a power cut in the wrong second would leave an empty file where 200 confirmed steps had been.

**Recent steps are rows in the database, and they never become many.** When the mark after them is there, **or** a drawing has 4 MiB of them, **or** an account 8 MiB, the oldest are packed as a block into one file and the rows go. Reaching one of the two only means that the server packs earlier; nobody is stopped. (8 instead of 64 since P15.23a measured it: with 64, about 150 accounts at the limit would fill the 10 GB of the database.) The mark only decides when steps are removed *for good*. A block ends at a mark and at a hand-over at the latest. Whoever sends faster than this job packs waits for it with that drawing. Blocks are the only thing the server packs itself: to compare one packed elsewhere it would have to unpack it anyway.

**Passing a drawing on is the one time the server puts a version together.** The receiver must not get an old whole version only because the newest one leans on it. So a job makes the newest version whole and the new starting point, one drawing at a time, again as bytes. Until then, seconds later, the receiver reads "This drawing is being prepared". Files from before `holder_from_seq` are never given to them.

**Sizes: to be measured (P15.23a).** That is the size of a record, a block, a whole version and a difference, for small and huge drawings, and the time to pack and open them. The figures that stood here before came from DXF files and from records that held commands, so they count no more. Until then the room of the database (§8.6) and the values above are assumptions, and **no room per person is promised**. What grows for good is one difference per 200 steps, and the files people bring along (plans, pictures, PDFs), which can be far more.

**Nobody meets a quota.** New drawings and files are not refused because a seat or a company has too much. Only who pays can store anything, so a stranger cannot fill the disk.

- **At 60 % of either share (database, files)** we are alarmed, early enough to add room.
- **High use tells us, not the customer.** A daily list names workspaces above `BIDCAD_NOTICE_GB` and those that grew unusually fast. Growth itself is looked at every 5 minutes, and an account that takes more than 1 GB in an hour is reported to us at once. We look and ask.
- **Above 80 % of either share** whoever sent least in the last 24 hours goes first, and **the last 10 % are not given to the account that filled most of the rest**: its work waits, sealed, in its browser until we have looked. This is no quota. Without it everybody would wait at that point; with it only the one who caused it does.

#### 3.7 Opening a drawing

A record runs nothing. But a drawing that somebody else made is still hostile input, and the owner of a company opens what their people saved.

1. **A worker of its own** with a fresh engine loads the version, its files and the records after it. It has nothing else: no settings, no profile, no other drawing, no key. It hands over the finished drawing and is ended. A crash or a full memory ends that worker and nothing else.
2. **The same checks as for a file (ADR-0005).** That a record fits is not enough, because the reader of DXF also cleans what it reads: finite numbers, lists of at most 10 million copies, materials, styles, texts. One check does this for a record and for a whole drawing, and it only accepts or refuses: a record is never repaired, because its digest would no longer fit. The reader of DXF goes on repairing, and a test requires that **every drawing it returns passes that same check**, so nothing opens that cannot be saved. Instead of fuzz targets, which need another toolchain, the gate changes real records at random: each is refused with the drawing untouched, or gives a drawing that passes the check.
3. **Whatever goes wrong** (crash, unknown content, wrong digest), the last good state opens, the records are kept, the log is told, and the person reads one line: "The last changes could not be opened. You see the drawing as it was at 14:05." That is all anybody ever notices.
4. **To go on from there**, a whole version goes up first, as a new step on top, and the next record starts from its digest. `append` refuses a record whose `before` is not the last `after`, so new work never hangs on a broken record.

Mostly there are no records to apply, because closing makes a version. The recovery after a crash in the same tab opens the sealed journal in the same way; the orders it replays today (`track.rs`) are then no longer needed. DWG files are read in a worker of their own in the same way (§8.5).

### 4. Strict separation

**Owner of everything is a workspace.** Signing up makes a personal one, in which the person is owner and holder at once. A company is another. There is no drawing without `tenant_id`.

#### 4.1 Two walls

**Server.** The workspace is in the path: `/api/v1/w/{workspace}/…`. The browser may *name* it, and the server looks up on every request whether this account belongs to it. The result is an `Access` value. Only the type `TenantTx` hands out database connections for content, and it can only be made from an `Access`. Every function on a drawing takes a `DrawingRef`, which only `open_drawing(tx, id, action)` makes. Forgetting the check does not compile.

**Database.** The wall inside the company is here as well, not only the one between companies:

```sql
alter table drawings enable row level security;
alter table drawings force  row level security;
create policy look on drawings for select to bidcad_app using (
  tenant_id = (select bidcad.tenant()) and (
       (holder_id = (select bidcad.account()) and (select bidcad.may('look', 'holder')))
    or (select bidcad.may('look', 'owner'))));
-- the same with 'edit' for insert and update (name, bin)

create function bidcad.may(act text, rel text) returns boolean
  language sql stable security definer set search_path = bidcad, pg_temp as $$
  select exists (
    select 1 from memberships m
      join subscriptions s  on s.tenant_id = m.tenant_id
      join drawing_rights r on r.action = act and r.relation = rel and r.status = s.status
       and r.seat = exists (select 1 from seats where tenant_id = m.tenant_id and account_id = m.account_id)
     where m.tenant_id = tenant() and m.account_id = account() and m.ended_at is null
       and (rel = 'holder' or m.role = 'owner'))
$$;
```

`may` reads membership, seat and payment itself. The server says only *who* asks and *where*, never what role they have. `drawing_rights` is filled from the one file of permissions (§4.4).

Records, history, versions and their files have the policy `exists (select 1 from drawings …)`. The policy of `drawings` applies inside it, so they inherit the wall. One condition is added: the holder sees them **from `holder_from_seq` on** (§6), the owner of the company all of them.

`TenantTx::begin` sets workspace, account and session, or that nobody asks (`bidcad.nobody` = `on`: a job, a message of the payment provider, somebody who signs up), with `set_config(…, true)` as its first statement. The values end with the transaction, so a pooled connection never carries them on. Not set means null, and no row matches. Foreign keys ignore row security, therefore they always contain the workspace: `foreign key (tenant_id, drawing_id) references drawings (tenant_id, id)`.

| Role | May | Pool |
|---|---|---|
| `bidcad_owner` | Owns the tables, runs migrations. Never used by the running server. | none |
| `bidcad_app` | Under row security: read content, make drawings, change their name. The bin, records, versions and files only through the functions below. No access to accounts, sessions, tokens. | 15 |
| `bidcad_auth` | Accounts, sessions, AI connections, company tables, payments, adding to `audit_log`. **No content at all**; what a company does with drawings goes through the functions. | 5 |
| `bidcad_rules` | Nobody can log in as it. It owns the functions and ignores row security inside them. | none |
| `bidcad_backup` | Reads everything (`BYPASSRLS`), only for the copies on the machine: each day, and before a change of the structure (§8.7). | none |

| Function | For | Does |
|---|---|---|
| `may(action, relation)` | the policies | see above |
| `take_pen`, `append`, `begin_upload`, `finish_upload` | `bidcad_app` | §3.3 |
| `bin_drawing(drawing, away)` | `bidcad_app` | Bin and back; closes the pen first |
| `end_session(session, reason)` | `bidcad_auth` | §2.3 |
| `here()`, `owned()` | the policies | The workspace of this transaction, if the person who asks belongs to it, or owns it |
| `my_role()` | `bidcad_app`, for the policy of the log | The role of the person who asks in this workspace, or nothing |
| `lock_order(order)` | `bidcad_auth` | §3.3. Locks an order and the subscription, before seats are put in |
| `lock_people(accounts)` | `bidcad_auth` | §3.3. Locks accounts, sessions and memberships of these people and of the person who asks, and says who belongs, with which role |
| `migrations_that_ran()` | `bidcad_auth` | Number, checksum and success of each migration, for the comparison at start (§4.1) |
| `leave(account)`, `hand_over(drawings, account)` | `bidcad_auth` | §6 |
| `close_account()`, `close_workspace()` | `bidcad_auth` | §6.1. Write `closed_at` for the person who asks, and nobody else can |
| `delete_what_is_due()` | `bidcad_auth`, for one background job | §6.1. Deletes what is due by the database's own times. It takes no name of what to delete |

These functions are short, stand in the migrations named `*_rules.sql` (one per area) and nowhere else, have a fixed `search_path`, and nobody may call them by default. They are what the review of §9.4 reads first. Row security holds for `bidcad_auth` too: in `tenants` and all tables with `tenant_id` it sees only rows of the workspace **or** of the account set for this transaction, and the workspace counts only if that account belongs to it. Money and the name of the company are for the owner. Without an account nothing of the workspace is seen or changed, unless the transaction says that nobody asks; then the workspace counts as it is. So a request in which the server forgets the person gets nothing. A person is never nobody. Neither of the two roles the server uses owns a table, is a superuser, has `BYPASSRLS` or is a member of `bidcad_rules`. The server checks this at start and refuses to run otherwise.

#### 4.2 Nothing to guess

- Public ids are random UUIDs (version 4). Version 7 would show when something was made. Order comes from `created_at`.
- "Not yours" and "does not exist" are the same 404: same body, same path through the code.
- Object keys are `t/<tenant>/<random>`. Equal files are stored once **only inside one drawing**. Otherwise the space used, or the speed of an upload, would tell a person that a colleague has the same file.
- Files are only served through the API, never by a public address of the storage.
- Drawings have no public links in the first version.
- **The program itself is in three folders.** `frame` (login, account, company, payment) is public. `app` (workbench and engine) is sent only to a session that may look at something, `use` (render, video, PDF) only to one that may use everything. The cookie decides that, because these files hold nothing of anybody. So whoever was invited without a seat gets the frame of the page, and the server sends nothing of the inside (R-80). The service worker deletes what it kept of `app` and `use` when the right ends.

#### 4.3 A forgotten test fails the gate

1. Routes can only be registered through the OpenAPI router (`utoipa-axum`), so a route that is not in the document does not exist. `cargo xtask layers` refuses `.route(` elsewhere, and `sqlx::query` outside the storage modules of `server-core`.
2. `apps/server/tests/isolation/` (one file per area) holds one row per operation, per socket message and per MCP tool: how to call it with an id of somebody else.
3. The test `every_operation_has_a_case` compares that table with the OpenAPI document, the enum of socket messages, `web-tools.json` and `permissions.json`. **Missing row or leftover row: failure.** Operations without any id (login, health) must be listed with a reason.
4. Each row runs as: nobody, another person, a member of another company, a colleague, an administrator, somebody invited without a seat, the owner without and with a seat, a former member, one who stopped paying, a place that was closed, and the rightful person. The rightful one must succeed, otherwise the row proves nothing. The others must get exactly what the file of §4.4 says, and for "nothing" exactly what a random id gets.
5. The two walls are tested **one at a time**: the server with a database role that ignores row security, and the database with raw SQL as each of these persons against every table, without the server.
6. Another test reads the catalogue of PostgreSQL: every table with `tenant_id` has row security enabled and forced, a policy for each role that may touch it and none that is always true, only composite foreign keys, no right to insert content for `bidcad_app`, and no function of `bidcad_rules` that everybody may call.
7. In the gate a missing test database is a failure, not a skipped test.

#### 4.4 One source of permissions (R-78)

`crates/server-core/permissions.json` says who may do what. The server reads it, the migration copies `drawings` into the table `drawing_rights` of the database, and at start the server compares both and refuses to run when they differ.

```json
{ "drawings": [
    { "status": ["active", "payment_failed"], "who": "holder", "seat": true,  "may": ["look", "edit", "use"] },
    { "status": ["active", "payment_failed"], "who": "owner",  "seat": true,  "may": ["look", "edit", "use"] },
    { "status": ["active", "payment_failed"], "who": "owner",  "seat": false, "may": ["look"] },
    { "status": ["read_only", "disputed", "blocked"], "who": "holder", "seat": true,  "may": ["look"] },
    { "status": ["read_only", "disputed", "blocked"], "who": "owner",  "seat": "any", "may": ["look"] } ],
  "operations": {
    "drawings.append":  { "drawing": "edit", "pen": true },
    "versions.content": { "drawing": "look" },
    "ai.allow":         { "drawing": "use", "extra": ["key"] },
    "people.invite":    { "role": ["owner", "administrator"], "extra": ["password", "usual browser"], "once": true },
    "people.role":      { "role": ["owner"], "extra": ["password", "usual browser"], "once": true } } }
```

These five lines are R-76, R-80 and R-81. **Who is in no line gets nothing.** `look` is to see it on the screen and to download it as a DXF file, `edit` to change it, `use` everything else: exporting, printing, rendering, video, the AI. `blocked` is an account or company we ended (`docs/legal/README.md`, N10): the same rights as `read_only`, and the database lets no payment and no program lift it.

- Each operation also says which extra proof it needs: `key` (a signature over this very request, §2.1; the person notices nothing), `password` (typed again), `usual browser` (§1). **Stopping the renewal asks for nothing but being logged in** (changed 2026-12-25: some states demand that stopping is as easy as buying; `docs/legal/README.md`, N2); a mail tells the payer at once, and it can be taken back until the period ends. Password and usual browser are asked for buying more, change of password or mail, roles, invitations, leaving, passing drawings on, closing a company and deleting the account. It lists the tables it touches and the fields each role sees.
- With every object the server sends the operations this person may do on it (`can: [...]`). The interface shows exactly these and **contains no name of a role**. Beside it stands **why** another one is not there, as one word for each, so that the page can say it in a sentence: `"why": { "drawings.append": "payment" }`.

| Word | It means |
|---|---|
| `session` | Not logged in here any more, or 12 hours without contact |
| `terms` | New terms wait for a yes (§7) |
| `payment` | The subscription does not allow it now |
| `seat` | This person has no seat |
| `holder` | Somebody else has the pen, or the drawing is with somebody else |
| `role` | It is for the owner, or for owner and administrators |

If several are true, the first one in this order is sent. A reason is only given for something the person may see anyway: what is not theirs stays a 404. `rights.changed` on the socket carries the same word, so an open page can say at once why the tools went. The word is empty when somebody may do more than before. What only lacks a proof is answered with 403 and one of two problems, `/problems/password-again` or `/problems/usual-browser`, so that the page asks for it instead of saying no.
- **Whoever may open a drawing may download it.** It is not a right of its own (decided 2026-12-25; until then the file had a word `download`). What is shown has to be sent, so the server cannot tell the two apart, and a right that only the page keeps would be a promise nobody can hold. The agreement on customer data promises the download at any time.
- **A download is a DXF file.** What is stored is a form of our own that no other program opens, so the engine in the browser makes the DXF from it. This is the one conversion that `look` allows, also to whoever stopped paying (R-81). Every other format is exporting and needs `use`.
- **The engine keeps to it too.** The worker that hosts the engine gets the rights when it opens a drawing. Without `edit` and `use` it runs only commands marked `look` in the list of §5.6 (moving the view, layers on and off for oneself, measuring, searching) and makes the DXF, and refuses everything else, however it was started: menu, command line, script or AI. Hidden buttons are the convenience, this is the rule.
- **What a changed client can still do on its own computer:** whoever may look has the drawing in their browser, and a downloaded file opens in any program. With a changed client they could edit, print or render *their own copy*. What they cannot do is save it in BidCad, use the AI, get the modules of `use` anew, or see one drawing more than the server allows.

**What this section asks of the file, line by line.** Decided on 2026-12-25; P15.2b brings it in.

1. The word `download` goes from the five lines and from the list of actions. A migration (area 0700) removes its rows from `drawing_rights`.
2. A new word `"paid": true` for operations: only while the subscription is `active` or `payment_failed`. It is set for `people.invite`, `invites.accept`, `people.role`, `seats.give`, `seats.take_back` and `company.hand_over` (§6).
3. `orders.create` becomes three. **What charges by itself asks; what leads to the page of the provider does not,** because there the person says anew how they pay:

```json
"orders.first": { "role": ["owner"], "once": true,
  "note": "Purpose `first`: no paid period runs. The first purchase, and beginning again. Leads to the page of the provider.",
  "tables": ["payment_orders", "accepted_texts", "subscriptions", "seats", "audit_log", "action_keys"] },
"orders.seats": { "role": ["owner"], "paid": true, "extra": ["password", "usual browser"], "once": true,
  "note": "Purpose `seats`: more seats in a period that runs. Charges what the provider has stored.",
  "tables": ["payment_orders", "accepted_texts", "subscriptions", "seats", "audit_log", "action_keys"] },
"orders.pay": { "role": ["owner"], "once": true,
  "note": "\"Pay now\": the page of the provider for an order that is open or failed. Buys nothing new.",
  "tables": ["payment_orders", "audit_log", "action_keys"] }
```

4. New ones, all `once` unless a reason stands there:

| Operation | Who | Asked again | What |
|---|---|---|---|
| `account.rename` | logged in | – | The own name |
| `account.mail` | logged in | password, usual browser | Change of mail (§1). The new address is confirmed with `auth.confirm` |
| `auth.mail_undo` | anyone, with the link; used once by its own row | – | Brings the old address back (§1) |
| `account.data` | logged in; reads only | password, usual browser: it hands over everything at once | *My data*: what is stored about this account, as a file |
| `account.activity` | logged in; reads only | – | Lines of the log about oneself, and each time we opened a drawing one holds |
| `account.delete` | logged in | password, usual browser | §6.1 |
| `terms.accept` | logged in | – | Yes to a new version of the texts (§7) |
| `company.leave` | member | password, usual browser | Leaving by oneself (§6.1). Not for the owner |
| `company.close` | owner | password, usual browser | §6.1 |
| `seats.give_up` | owner | – | A bought seat ends at the next renewal, or that is taken back. Paying less must be as easy as stopping |
| `versions.name` | `edit` on the drawing | – | A name for a version (§3.2) |

**Three tests.** (1) `permissions_server_and_sql_agree`: every combination runs against the server and, separately, in SQL; both must equal the file. (2) `visible_works_hidden_is_refused`: a browser opens every screen as each kind of person, every visible control must work, and every operation not offered is called directly and must be refused. (3) `permissions_by_hand`: a dozen sentences written by hand and never generated from the file, such as "an administrator never reads the drawing of a colleague" and "whoever has no seat reads nothing, the owner excepted". Without it one wrong line would open both walls and all generated tests would agree.

### 5. The AI connection

**The server only relays.** It checks who calls and passes the call to the tab in which the person has the drawing open. The engine there executes it, so the person sees it live, and the server needs neither engine nor graphics.

#### 5.1 What the person does and reads

**Four steps: copy an address, paste it in the AI, log in, allow.** The words "connector", "MCP", "token", "server", "authorize" and "client" appear on no screen, with one exception: "MCP" stands in the address that is copied and under *Show me how*, because the person will meet it in their AI. The menu entry is **Your AI**. `{AI}` is the name the program gives itself, `{domain}` where it comes from. The interface is English only for now (R-43). These texts go into the catalogue of `packages/i18n` like all others, so another language can be added later without touching the program.

**1. In BidCad, "Your AI"**

> **Use your own AI on this drawing**
> 1. Copy this address. `https://…/mcp` **[Copy]**
> 2. In the settings of your AI, add a new connection and paste the address.
> 3. Log in to BidCad if it asks you.
> 4. Choose **Allow**, and come back here.
>
> Keep BidCad open while your AI works. **[Show me how]**

*Show me how* gives the steps for an AI program in general: where such programs usually have this setting and what it is called there ("connector", "MCP server"), again with the address to copy, and a link to the manual. It names no program.

**2. The AI opens a page of BidCad.** Logged in in this browser: the question of step 3 appears at once. Not logged in: the normal login with one line above it, "Log in to connect {AI}." If the account is open in another browser, the question of §2.2 comes first, as always.

**3. The question**

> **Allow {AI} to work on your drawing?**
>
> **It can** see the drawing you have open, draw in it, and make renders, videos and exports of it on this computer. BidCad keeps the drawing as it was before.
> **It cannot** open your other drawings or the files of your computer, and it cannot delete or share a drawing.
>
> **What {AI} reads of your drawing is sent to the company of that AI.** What happens to it there is decided by your agreement with that company, not by BidCad.
>
> It works only while BidCad is open and you are logged in. You can end it at any time.
> Asked by: **{domain}**
>
> **[Allow]** [Do not allow]

*Allow* can be pressed one second after the page is visible and in front, and that second starts again when the window changes. So a double click begun on another page does not land on it. One of these lines is added when it applies:

| When | Text |
|---|---|
| The answer goes to another address than {domain} | "The answer goes to **{address}**, which is not the same. If you do not know it, choose **Do not allow**." |
| The answer goes to a program on this computer | "The answer goes to a program on your computer (**{address}**). Allow it only if you have just connected it yourself." |
| "Your AI" was not opened in BidCad during the last 15 minutes | "You did not start this in BidCad. If somebody sent you a link, choose **Do not allow**." |
| Another AI is connected | See below; it replaces the buttons |

**4. Back in BidCad**, a strip above the drawing:

> **{AI} is connected to this drawing.** Try asking it: "What do you see in my drawing?" **[End]**

While it works: "{AI} is drawing … **[Stop]**".

**Every other moment**

| Moment | On the BidCad screen | What the AI gets, to say it to the person |
|---|---|---|
| **BidCad is closed**, or nobody is logged in | Nothing, it is closed | "BidCad is not open. Please open BidCad, log in and open your drawing. Then ask me again." |
| Open, but the tab does not answer | Nothing | "BidCad is not answering. Please click on the BidCad window so that you can see your drawing. Then ask me again." |
| Logged in again, not confirmed yet | "**Go on with {AI}** ({domain})**?** It can see this drawing, draw in it, and make renders, videos and exports of it on this computer. What it reads is sent to the company of that AI. **[Go on]** [Not now] [Remove]" | "BidCad is waiting for you. Please go to BidCad and choose Go on. Then ask me again." |
| **Another AI asks to be connected** | "**{Old AI} is already connected.** Only one AI can work with your account at a time. If you allow {New AI}, {Old AI} is disconnected. **[Use {New AI}]** [Keep {Old AI}]", under the text of step 3 | – |
| The AI that was replaced asks again | Nothing | "Another AI is connected to this BidCad account now. Only one can work at a time. To use me again, connect me again in BidCad under Your AI." |
| No drawing open | Nothing | "No drawing is open in BidCad. Please open one. Then ask me again." |
| Another drawing in front | "{AI} works on *Plan A*. **[Work on this one instead]**" | "You are looking at another drawing in BidCad. Go back to Plan A, or choose Work on this one instead." |
| The person is in the middle of a command | Nothing | "You are in the middle of something in BidCad. Finish it, then ask me again." |
| Subscription not paid | "Your AI can work again when the subscription is paid." | "The BidCad subscription is not paid. You can open and download your drawings, but I cannot work on them." |
| Owner of a company without a seat | "Your AI can work here when you have a seat of your own." | "You can look at this drawing, but you have no seat of your own in BidCad. I cannot work on it." |

What we cannot word: when a permission is gone for good, the AI's own program shows its own message and offers to connect again. For the 10 minutes after a replacement the old token therefore still gets the explanation above, and nothing else.

#### 5.2 Signing in

- `/mcp` is the resource. Without a valid token it answers 401 with `WWW-Authenticate` and `resource_metadata`. `/.well-known/oauth-protected-resource/mcp` and `/.well-known/oauth-authorization-server` describe it, with `code_challenge_methods_supported: ["S256"]`, `authorization_response_iss_parameter_supported` and `client_id_metadata_document_supported`. BidCad is its own, minimal authorization server: authorize, token, revoke. One scope, `drawing`.
- Authorization code with PKCE S256 only, used once within 60 s. `resource` is required and must be the address of `/mcp`. The answer carries `iss`. Redirect addresses must match exactly; for loopback addresses only the port may differ (RFC 8252).
- **Clients** identify themselves by a client ID metadata document. The server fetches it over HTTPS from public addresses only (checked after resolving, and connected to that same address), without following redirects, 10 KiB and 5 s at most. Its `client_id` must be exactly the address it came from. The name is cut to 40 characters, letters, digits, spaces and `. - _` only, so that it cannot imitate one of our sentences. Registration of older clients is not in the first version (§11).
- **The question** of §5.1 needs a live session and is answered with a proof over this very request (§2.1). No codes to type, because those are easy to obtain by fraud. Both hosts, of the document and of the redirect address, are shown, because anybody can choose a name and well-known sites also store documents of strangers.
- **Small windows.** Some websites open the sign-in in a small window and need its link back to them, which our opener policy `same-origin` cuts. The page with the question is therefore a document of its own, without the engine, with policy `unsafe-none` and `frame-ancestors 'none'`. **The login keeps `same-origin`**: with the link intact, the website behind the window could exchange the login page for a false one while the person types. Whoever has to log in first presses "connect" once more in their AI.

#### 5.3 Two locks

| Lock | Opened by | Closed by |
|---|---|---|
| **Permission** (`ai_connections`, refresh token) | The question of §5.1, the first time | Disconnect, 30 days unused, a raised `epoch` (§1), misuse, another client connected |
| **Activation** (`active_session`) | One click in **each** new session: "Go on with {AI}?" | The end of that session, in the same transaction |

A token by itself opens nothing. A call works only if the permission is valid, the connection is activated in the session that is live now, and the tab is present. This is easy (no new sign-in every day) and ends with the session (R-69), at the latest after 12 hours without activity, which an AI cannot prolong for ever (§2.4). The pause after 60 minutes of the earlier design is gone: it would have stopped long work for no gain.

- **One connection per account**, by a unique index as in §2. A second client is told on the BidCad screen what is connected and since when, and must be confirmed.
- **Access token**: opaque, 10 minutes, only its hash is stored, valid only for `/mcp`.
- **Refresh token**: opaque and random, each used once. AI clients sometimes renew twice at the same moment, or lose the answer. So for **30 s** a repeat gets **another** successor, a sibling. As soon as one sibling is used, the others are dead. Whoever shows a dead sibling, or an old token after the 30 s, proves that two copies exist: the whole permission is revoked and the person is told. A thief who renews and waits therefore holds a sibling that the real AI has killed, or makes the real AI show an old token. The price: an AI that lost an answer for longer than 30 s has to be connected again.
- The right `use` on this drawing is asked **at every call**, not only at the activation.

#### 5.4 Transport

- `rmcp` with revision 2026-07-28. Older clients that still start with `initialize` are served on the same address without a protocol session.
- `Host` must be ours. A request with any `Origin` other than ours gets 403. No cross-origin headers. The cookie is never looked at on `/mcp`.
- `tools/list` is answered from the data file, with or without an open tab.

#### 5.5 One call, and no rate limit

1. The AI client asks `drawing_info` and gets a **drawing handle** (random, valid for this activation and this drawing). Every other tool needs it, and every answer names the drawing.
2. Calls go to the tab marked **"AI works here"**, at first the one in which it was activated, and to the drawing that was in front then. If the person brings another drawing to the front, nothing runs and the AI is told so. Only the person moves the mark. The AI never slips into another drawing.
3. If the person is in the middle of a command, the call waits up to 10 s and then says so.
4. The tab runs it as **one undo step** labelled with the client, and it is **one step of the history** (§3.1), however large it is and also inside a group of the person. If it fails, that step is taken back completely. The helper in the engine for this comes with P15.5a.
5. The result goes back with the state of saving.

| Situation | Answer (as a tool result the AI can read) |
|---|---|
| No live session, not activated, wrong drawing, person busy, not paid | The texts of §5.1. `not-run` |
| No tab present, or it does not take the call within 5 s (closed, asleep, frozen) | "BidCad is not answering …" (§5.1). `not-run` |
| Socket broken after the tab took the call | `may-have-run`. A changing call is never sent twice (§8.2); the text says to look at the drawing first. |
| Time over | 30 s, or 120 s with progress for tools marked `long`. The tab stops where the engine can, and takes the step back. |
| Cancelled (the client closes the answer) | Not started: dropped. Running: as above. |

**There is no limit per minute, hour or day (R-87).** An AI works as fast as the engine on the person's own computer can. What stays is order and memory, not a rate:

- **One after the other.** Two calls into one drawing at the same moment would mix, so the calls of one account run in the order they came.
- **Size** of one request 1 MiB, of one text 256 KiB (longer lists in pages), of one picture 1600 px and 2 MiB. Pictures travel as one binary message from the tab, stay in memory until they are sent, and are never stored.
- **Whoever is too fast waits.** The server reads the body of a call only when its turn comes and there is room: 16 calls of one account are held, and 64 MB for all accounts together. Room is given account by account, so nobody's first call waits behind somebody else's second. Everything beyond waits unread in its connection, where it costs the sender's memory and not ours. A call that waits longer than 15 s gets a sign of life, so that nothing in between closes it.
- **Calls open at the same moment:** at most 256 of one account and 2,000 of all; above that the account with the most open calls gets 503 with `Retry-After: 1`. **This ceiling protects the memory and the connections of the server and is not a limit of speed** (R-87): the calls of one account run one after the other anyway, and 256 waiting ones are 15 seconds of work at the highest speed named below.
- **AI calls have their own small line to the database** (3 connections). Saving and logging in never wait behind them.

**What an endless loop costs.** One call has to go from the AI to the server, to the tab and back before the next one starts. With 60 ms for that journey no account passes about 17 calls a second, however hard its AI tries. Each costs the server one short look into the database and one message in each direction; assumed half a millisecond, that is 1 % of one core. A hundred endless loops at the same moment would need about one core, which is all the program has (§8.6); then they wait for each other, and saving goes first. The heaviest loop asks for pictures: about 3 a second of 150 KB, half a megabyte per second in and out; P15.19 checks what the hosting company includes. The real load is on the computer of the person whose AI loops, and they see it and press *Stop*. P15.13 measures these numbers; they are estimates here.

**On screen:** a strip with the client's name and what it is doing, *End* always visible. The log keeps tool, drawing, outcome and number **per minute**, so a loop makes one line a minute and not a thousand. Never the content.

#### 5.6 The list of what is allowed

One file, `crates/mcp/web-tools.json`, says everything, and it is the only thing a reviewer has to read. The server takes this file and nothing else of `crates/mcp` (§8.5):

- **Tools**: name, description and schema (written into it from `crates/mcp`, a test compares), effect (`read`, `draw`, `make`), `long`, limits.
- **Commands**: *every* command of the registry with `allow` or `refuse` for the AI and a reason, for allowed ones the parameters that are refused, and the mark `look` for those that also run without the right to edit (§4.4).

A tool or command that is not in the file does not exist on the web. A test compares file and registry in both directions and fails when either has something the other does not.

| | Tools |
|---|---|
| `read` | `drawing_info`, `query_entities`, `find_text`, `list_commands` (allowed ones only), `picture` (what `render` does, without a path), `model_help`, `model_read`, `model_list`, `model_schedule` |
| `draw` | `execute`, `model_apply`, `model_from_plan`, `model_storeys`, `model_check` (it can repair), `model_views` (it makes them), `undo_last` (only its own last step, by the helper of §5.5 and not by the command) |
| `make` | `model_render`, `model_video`, `model_export`, all without a path: the AI starts them itself and the finished file waits in the tab (§5.7) |
| Not on the web | `command_line`, `script`, `new_drawing`, `open`, `save`, `cancel`, `screenshot`, `ui_inspect`, `ui_click`, `model_video_preview` |

`path` is refused in every tool. Commands refused, found in `crates/engine`:

| Reason | Commands |
|---|---|
| Read a file | `open`, `recover`, `drawingrecovery`, `import`, `import3d`, `attach`, `xattach`, `xref`, `-xref`, `xopen`, `xbind`, `compare`, `datalink`, `datalinkupdate`, `pdf.sheets`, `pdf.picture`, `pdf.import`, `linetype`, `-linetype`, `aliasedit`, `reinit`, `plotstyle`, `-plotstyle`, `stylesmanager`, `-stylesmanager` |
| Read a file through a parameter | `insert` (file), `picture.add` and `model3d.apply` (`path`), `new` (template), `hatch` and `hatch.patterns` (pattern file), `pagesetup` and `-pagesetup` (import) |
| Write or hand out a file | `qsave`, `saveas`, `wblock`, `export`, `-export`, `exportpdf`, `plot`, `publish`, `pdfbook`, `export3d`, `render3d`, `model3d.tour.video`, `model3d.tour.sheet`, `tableexport`, `dataextraction`, `eattext`, `audit`, `document.bytes`, `plottermanager`, `-plottermanager` |
| Run other code | `script`, `lisp`, `appload`, `lisp.entmake`, `lisp.entmod`, `lisp.entdel` |
| **Take away the way back** | `undo`, `u`, `redo`, `mredo` (`undo` can switch the history off and empty it) |
| Leave the drawing, or change what belongs to the person | `new`, `close`, `closeall`, `document.switch`, `share`, `options`, `fonts.remove`, `setvar` for settings of the profile, the clipboard commands |

The engine itself has no command that uses the network. Only `crates/film` starts another program, and it is native only and not part of the web build. The list above was made by reading; the file is complete only when the test of the registry passes, and P15.9a builds it.

`execute` is checked **twice**: by the server before it relays, and by the tab before it runs. A nested form (`execute` that starts another command by name) is checked the same way.

#### 5.7 Text in a drawing is not to be trusted

A drawing from a third party can contain text that tells the AI what to do. BidCad cannot prevent an AI from believing it. So the limit is **what it can reach at most**: read the one drawing the person chose, and change it. It cannot reach another drawing, a list of drawings, a file, an address, a message, an account or a setting. Text from the drawing is returned as data in its own fields, with a note in the tool's description.

**The way back is the version `before_ai`, not the undo history.** It is made before the first change in **each drawing and each activation**, on the server, where no AI reaches it, and the change waits until the server has confirmed it. Undo alone would not do: it ends after 2,000 steps, and the history keeps single ones for the last 1,000 (§3.6). A busy AI fills both. The screen therefore promises the version, not the undo.

**Renders, videos and exports are started by the AI, without a click of the person** (effect `make`; decided by the orchestrator on 2026-12-24: asking an AI for a film is the use of the product, and a question at every one would stop an AI that works alone).

- The person has allowed the AI for this drawing already. The screen shows what is being made, how far it is, and *Stop*. It comes out in the format, size and quality asked for (R-94). It counts as activity only within the limit of §2.4.
- It runs in the tab, one at a time; further ones wait in line, and the line can be emptied with one click. The AI learns that it began, how far it is and that it ended.
- **No file is put on the computer by itself.** Finished files wait in the tab under *Finished files*, sealed and kept as §3.5 says, and the person saves them with a click, or once chooses a folder for them. The AI never names a path and never gets the file, only a small picture of it through `picture`.
- A text in a drawing can at most make the computer of the person work until they press *Stop*.

**Deleting and sharing.** The first version offers the AI no tool for either. The test of the file refuses one, and it refuses a tool that makes a file with any effect other than `make`.

#### 5.8 Is this really the most secure way?

**It is the most secure one that works with the AI people already have and needs nothing installed. It is not the most secure one that can be imagined.** Compared:

| | A copied key | A library or program of our own | **Sign-in with permission (chosen)** |
|---|---|---|---|
| What the person does | Copies a secret text into the AI | Installs something and keeps it up to date | Copies an address, logs in, allows |
| What a thief needs | The text, once | Control of the computer. A key in the hardware could not be copied at all | The refresh token, **and** the owner logged in with the connection confirmed at that moment |
| How long a stolen one works | Until somebody notices | – | Until the real AI renews its own, about 10 minutes while it is in use. Waiting does not help the thief (§5.3). If the real AI is idle, until it is used again or the person ends the session |
| Passing it to others | Trivial and invisible | Harder, but a program on a customer's computer can be copied and changed | Copies find each other out. One relay for many people is not found out (§9.1) |
| Ending with the session | No | Only if the server decides it anyway, as here | Yes |
| Works with AI programs on the web | With some | **No**, they cannot reach a program on the computer | Yes |
| What it leaves open | Nearly everything | Installing on every system, one more thing that can be attacked, and the owner excluded installers (R-62). It does **not** help against a deceived AI | The gaps below |

A program of our own would really be better at one thing: a key that cannot be copied. The same can come later without it, when AI programs support tokens tied to a key (RFC 9449); it would be one column in `ai_tokens`.

**What the chosen way leaves open, and which test watches it.** Watching means: the test fails when the gap becomes larger than written here. It does not close it.

| Gap | Why it stays | Limit | Test |
|---|---|---|---|
| A stolen token works in parallel for a while | The token lies with the AI program or its company | One open drawing, one call after the other, visible on screen, the version before it kept, until the next renewal shows two copies | `stolen_token_reaches_one_open_drawing`, `patient_refresh_copy_is_found` |
| One relay serves many people | From outside it looks like one AI | §9.1, third case | `one_connection_one_call` |
| What the AI reads leaves BidCad | That is what the person asks it to do, and a company cannot switch it off (R-79) | Only the open drawing, and only after reading the sentence of §5.1. The owner of a company sees which AI read which drawing (§6) | `permission_text_is_complete`: the sentence is there before the button can be pressed, in every language the interface has; `log_names_every_read` |
| A drawing deceives the AI | No method known today prevents it | Reach of §5.7. **Outside BidCad the AI may have other tools** (mail, web) and could send what it read there; we cannot see or stop that | `hostile_drawing` for our side only. The manual says it plainly |
| The person allows a stranger's program | Names can be imitated | Both addresses shown, warning when they differ and when it was not started in BidCad, works only while the person is there | `redirect_host_is_shown`, `unasked_request_warns` |
| A mistake of our own in the sign-in | It is our code | Small, standard, one scope | Conformance tests, and the review of §9.4 |

### 6. Companies

| | Owner with a seat | Owner without | Administrator | Member | No seat (not the owner) |
|---|---|---|---|---|---|
| Drawings of the company | all: look and edit | all: look | own ones | own ones | none |
| Download as DXF | yes | yes | own ones | own ones | no |
| Export, print, render, AI | yes | no | on own ones | on own ones | no |
| Put a drawing in the bin | all | no | own ones | own ones | no |
| Pass drawings to another person | yes | yes | no | no | no |
| See people and seats, invite, give and take back seats | yes | yes | yes, not the owner's and not other administrators' | no | an administrator: yes |
| Name administrators, buy seats, pay, close the company | yes | yes | no | no | no |
| Read the log of the company | everything | everything | people and seats, without names of drawings | no | an administrator: as before |
| Leave by oneself | no: closes the company, or it is passed on | no | yes | yes | yes |

A company has **one owner** (a unique index), so "the last owner leaves" cannot happen. Memberships, seats and invitations are checked by triggers in the database as well (`0007_guard_rules.sql`): only the owner changes roles, invites with a role, and touches their own row or seat or those of an administrator; an administrator may touch their own. The role of the owner never changes, and the owner leaves last. An ended membership never comes back; joining needs an open invitation to that very address, from somebody who may still give it, and uses it up; a first owner exists only in an empty workspace. An address has one open invitation: a newer one withdraws the older. A goodbye withdraws the one to that address and those this person wrote, and an invitation older than the last goodbye never counts. An order gives as many seats as it was paid for, and a workspace gets no new one beyond what its orders of today paid for. It is active only for a period that an order paid for.

- **Whoever was invited and has no seat** sees the frame of the page: the name of the company, their own account, and "You have no seat yet. Ask {owner}." The name of the owner is the one name it gets. The server sends nothing else, neither names of drawings nor of other people, nor the program (§4.2).
- **An administrator without a seat** looks after people and seats as before, because these pages are in the frame and hold no drawing. They see no drawing, their own neither.
- **After paying stopped** (`read_only`, `disputed`, `blocked`) a company can pay, look, download, and end memberships and sessions. It cannot invite, let an invitation be accepted, give or take back seats, change roles or pass drawings on (`"paid": true` in the file, §4.4). When somebody leaves then, the page asks neither of the two questions below: the seat stays free and the drawings wait for the owner.
- **Seats stay with their people when paying stopped,** so that everybody still opens what is theirs. Only when a new purchase has fewer seats than there are people with one, the page to pay asks the owner **who keeps one**. The answer is stored with the order (`keep`), and `apply_order` takes the others in the step that gives the period.
- **Invite:** a notice by mail, or the same link sent any other way. 7 days, tied to that address, for members only unless the owner invites. Whoever has an account logs in and accepts; whoever has none signs up first. An invitation remembers who wrote it and **dies when that person leaves or loses the role**. So nobody can invite their own private address on the way out.
- **Somebody leaves (R-85): one step, one transaction.** The page asks two things at once:

> **{name} leaves**
> Their seat goes to: [a person of the company / a new address / nobody yet]
> Their 34 drawings go to: [the same person / somebody else / stay with me]
> They are logged out now. Everything they saved stays in the company. **[Done]**

  `leave(account)` ends membership, seat, invitations and session, takes every drawing from them (`holder_id` empty), and gives seat and drawings to the chosen person if the **owner** does it. The seat of the receiver is locked meanwhile, so it cannot be taken away in the same moment.
- **When an administrator does it**, the second question is replaced by "Their drawings wait for {owner}, who passes them on." The seat changes hands at once and the new person can start with an empty list. The owner finds a line in BidCad: "{name} left. 34 drawings are waiting. {administrator} gave the seat to {new name} ({mail}, in the company since today). **[Give them to {new name}]** [Somebody else] [Keep them]". The click is sent with a proof over exactly this list and this person (§2.1), so a stolen pass cannot do it.
- **Drawings never follow a seat.** Giving the seat back to the same person, a second account, or a mailbox taken over after somebody left brings nothing, because the drawings have no holder until the owner names one. That closes the detour of finding 5.
- **Whoever loses only the seat** stays the holder of their drawings: nothing moves. Without a seat they see none of them, as R-80 and the lines of §4.4 say, and with a new seat they find them again. The owner sees them all the time and can pass them on to somebody else (`hand_over`).
- **What the receiver sees:** the drawing as it is now and everything from then on. Older versions, and texts and files deleted long ago, stay visible to the owner of the company alone, by one number (`holder_from_seq`, the newest version at that moment, which is made whole first, §3.6) that the policy of the database reads. The owner can open the past to the receiver, drawing by drawing. Passing on works back again in the same way, asks for the password outside the step above, and is written to the log and sent as a notice.
- **Work that a former member did without network** is not accepted, and the key of that workspace is not given out any more. If it matters, the owner gives that person a seat and that drawing again; the work then arrives as a separate version.
- **Change of a seat:** a seat goes to a *different* person at most once in 30 days, counted from the last acceptance. **A guard of the database keeps this too** (P15.10), with the exceptions of this paragraph and from its own columns, which nobody else may write. Taking back is always immediate. An invitation that nobody accepted does not count. The owner may always take a seat for themselves, and that step does not restart the count. Whoever changes the mail address of an account to pass on a seat is not stopped; the change is shown to the owner in the log.
- **Own membership and a company seat with one mail:** one account, one password, **one live session**. The person switches the workspace inside it, and it never counts as a second place. When somebody leaves the company their session always ends, also when they were in their own workspace: one rule, no exceptions to test. The personal workspace and its membership stay.
- **The AI of the people cannot be switched off (R-79).** Said before buying: "The people of your company can connect their own AI to the drawing they have open. What it reads is sent to the company of that AI. You see in the log which AI read which drawing. You cannot switch this off."

#### 6.1 Leaving by oneself, closing a company, deleting an account

Decided on 2026-12-25. What it has to keep is promised in the [privacy text §7](../legal/privacy.md#7-deleting-your-account).

| | Who | What happens at the click, in one transaction |
|---|---|---|
| **Leave a company** | Administrator or member | As "Somebody leaves" above, without its two questions: the seat is free, the drawings wait for the owner, the session ends. The owner reads a line and gets a mail. The guard of the memberships lets only owner and administrators end one today; P15.10 widens it for one's own |
| **Close a company** | Owner | The page asks twice and offers the download first. The renewal stops, everybody's session, AI connection and membership ends, invitations are void, the owner leaves last. Everybody who belonged gets a mail |
| **Delete an account** | Everybody for themselves | Asked twice, download offered first. First the person **leaves every company** as above. Then the renewal of their own workspace stops, session and AI connection end, and nobody can log in any more. **The owner of a company cannot do it** before the company is closed or we have passed it on; the page says so with the name of the company |

From this moment on nobody reaches anything of a closed workspace, because nobody belongs to it. The click writes `closed_at` and deletes nothing. It cannot be taken back.

**What is left, and for how long**

| | What becomes of it |
|---|---|
| Mail address, password, name, country and state, `vault_salt`, known browsers, links, tickets, sessions, AI connection and its keys | Emptied or deleted in the first run of the job, within the hour. The address is free again. Without `vault_salt` nobody can open work any more that lies sealed in a browser (§3.5) |
| The name at steps in drawings of a company | **Stays there** (privacy §7). The job copies it into the ended membership before it empties the account, so it is seen in that company and nowhere else, and goes with the company |
| Drawings, versions, records, files and log of the closed workspace | Kept 30 days unseen, because we have no copy against a mistake of ours (S1), then really deleted, and with them the workspace. The daily copies of the database forget them two days later (§8.7). All of it within the 60 days we promise |
| Log and drawings of a company the person belonged to | Stay with the company |
| Orders | 7 years after the payment, with name and address of the bill, which the books need. The mail address is not in them |
| Agreed texts | 3 years, or 1 year after the end of the subscription if that is longer (N1). Without the mail address: the order beside them says who it was. The row of the subscription stays as long, for its last day |
| Proof that a reminder went out | 3 years, without the address |
| **The account itself** | A row with its number and nothing else: **"former person"**. It stays only while something above still names it, and so does the empty row of the workspace. Then they go too |

**An account that never confirmed** (§1) holds nothing. After 30 days it goes whole: account, agreed texts, workspace.

**Who deletes.** One function of the database, `delete_what_is_due()`, called by one background job every hour. It takes **no name of what to delete**: it finds by its own columns and its own clock what was closed and when. So a mistake in the program cannot hit the wrong one. Each call does one small piece and says whether more is due. The function stands in a migration of P15.20b (area 0800, `*_deleting_rules.sql`), which also changes the guards that refuse to remove a membership, and lets the fields of an account be empty only when `emptied_at` is set. The same function removes, a day after their end, tickets, links, questions of an AI, keys and counters, and what [N9](../legal/README.md#3-what-the-program-must-do-because-of-the-law) lists.

**Who may remove what.** The rights stand in the SQL (`0006_walls.sql`), and it counts:

| May be removed by | What |
|---|---|
| `bidcad_auth`, the server program | Known browsers, links, tickets, counters, mails, everything of an AI connection, seats of the workspace it works for, action keys. An account too, but only while no membership, order or drawing names it, and everybody has a membership from the first moment |
| `bidcad_app`, the server program | Nothing |
| Only the function above, with the rights of `bidcad_rules` | Drawings, records, versions, files, memberships, workspaces, subscriptions, orders, invitations, reminders, agreed texts, sessions, log. **Its migration gives none of the server's roles a right for this** |

**Who may close.** `closed_at` is written only by `close_account()` and `close_workspace()`, for the person who asks, with a live session. `bidcad_auth` may change every column of `accounts` today, so the same migration takes that right back and names the columns one by one. **What this does not hold:** the database believes whom the program names, so somebody who has taken over the server program can close accounts in the names of others. Then drawings are still there for 30 days, the emptied fields for two days in the daily copy (§8.7), and the daily mail to us says how many were closed.

**In which order, and what a breakdown leaves**

1. The person: name into the memberships, fields empty, sessions and connections gone, `emptied_at`. This waits for nobody. Beside it the subscription at the provider is ended (`end_now`), again and again until the provider confirms; its row stays at least until then.
2. All files of the closed workspace are marked (`removed_at`). Nothing is gone yet.
3. 30 days later: records, versions, blocks and uploads go, drawing by drawing. Now nothing names the files.
4. The job that removes files (P15.5b, S1) deletes each marked one **from the disk first and its row afterwards**. "Not there" counts as deleted. The row goes by a function of the database that takes only a file which was marked long enough and which nothing names.
5. A drawing without files goes, then the workspace without drawings, then the row of a person nobody names.

Each piece is one transaction and looks only at what is still there. If the server stops in the middle, the piece under way never happened, and the next run finds the same thing due again. No step needs to know how far the last one came, and doing one twice does nothing (R-88). Because the row of a file goes last, no file is ever left on the disk that nobody knows.

Tests: `nothing_undue_is_deleted` (the function is called with every kind of account), `deleting_goes_on_after_a_stop` (stopped after each piece), `former_person_keeps_no_field`, `name_stays_at_steps_of_the_company`, `unconfirmed_account_goes_whole`, `only_the_function_removes`, `closing_needs_the_person`.

### 7. Subscriptions

```mermaid
stateDiagram-v2
  state "pending" as Pending
  state "active" as Active
  state "payment_failed" as Failed
  state "read_only" as Reading
  state "disputed" as Disputed
  state "blocked" as Blocked
  [*] --> Pending: signed up
  Pending --> Active: paid
  Active --> Failed: a charge fails
  Failed --> Active: paid
  Failed --> Reading: 7 days are over
  Active --> Reading: renewal stopped, last day over
  Active --> Disputed: a payment is taken back
  Disputed --> Active: paid
  Reading --> Active: paid
  Active --> Blocked: we end it, by hand
  Blocked --> Active: we begin it again, by hand
```

Two ways lead to `read_only`: 7 days after a charge that failed, and the end of the last paid day when the renewal was stopped. From `payment_failed`, `read_only` and `disputed`, paying leads back to `active`. `blocked` can follow on every state, not only on `active`, and no payment lifts it.

| State | Look, download as DXF | Everything else |
|---|---|---|
| `pending` (never paid) | nothing there: only the page to pay | no |
| `active` | yes | yes |
| `payment_failed` (7 days) | yes | yes, with a notice to who pays |
| `read_only` | yes, what is theirs | no: no editing, no exporting, no rendering, no AI |
| `disputed` | the same as `read_only`, at once | no |
| `blocked` (we ended it) | the same as `read_only` | no; only by hand it begins again |

- In a company "what is theirs" is: for the owner every drawing of the company, for the others their own, if they had a seat. Enforced in server, database and engine (§4.4).
- When a subscription becomes `read_only` while someone is drawing, the pen closes by §2.3 with the last work saved. The session stays.
- **Stopping the renewal counts from our own note, at once,** whether the provider answers or not. The provider is told again and again until it confirms. If it charges all the same, that payment is given back in full. The state stays `active` until the end of what was paid and is `read_only` after it; until then stopping can be taken back.
- There is no free plan and there are no levels.
- **Paying what failed:** *Pay now* on *Account → Subscription* opens the page of the provider for that order (`orders.pay`), a renewal too, as long as nothing has taken its place. The page can be paid for one hour and can be opened again. The mail about a failed payment links to *Account → Subscription*.
- **New terms.** What the [terms §16](../legal/terms.md#16-changes-to-these-terms) say counts: a mail and a line in BidCad 30 days before, and what is paid runs to its end under the old ones. Whoever pays agrees by not stopping the renewal; nobody is held up. **A person in a seat pays nothing and has nothing to stop:** the legal texts are silent about them. They are shown the new text at their first login in the first period it counts for, and accept it before they go on; until then they look and download. Each yes is a line in `accepted_texts`.
- **No refunds (R-75)**, said above the button. **The words, the box for the renewal, the mails and the few cases in which money goes back stand in `docs/legal/before-paying.md` and `terms.md` §7 and are binding for this section** (they replace a shorter sentence that stood here); what the law asks of the program is the list N1 to N15 in `docs/legal/README.md`. A charge that was taken **twice by mistake** is not a refund in this sense and is given back.
- **Prices** (R-71), per person, the same for a seat of a company, in US dollars whatever the country:

| Month | Quarter | Year |
|---|---|---|
| 249.00 | 690.00 | 2,490.00 |

- They are data, not code: `crates/server-core/prices.json`, whole cents, one currency, each entry with an id that is never reused. A subscription keeps the id it was bought with; a new price is a new entry and counts from a renewal on, never in the middle of a period.

```json
{ "currency": "USD", "prices": [
  { "id": "2026-month",   "period": "month",   "cents": 24900 },
  { "id": "2026-quarter", "period": "quarter", "cents": 69000 },
  { "id": "2026-year",    "period": "year",    "cents": 249000 } ] }
```

- No levels, no trial, no discount codes, no offer for first customers. There is no field for any of them.
- A company has one period and one renewal date. A seat bought in between costs the remaining days: `cents × days left / days of the period`, rounded half up to a cent. Example: a yearly seat with 100 of 365 days left costs 682.19. A seat given up ends at the next renewal.
- **Every payment is an order of ours first** (`payment_orders`): what, how many seats, net amount, currency, for which period, and until when it can be paid: one hour, and never past the end of that period. The browser sends only period and number of seats; the server makes the amount. The number of the order goes to the provider, with the workspace and the mail address of who pays, and comes back with every message, so a payment always pays exactly its own order. Seats exist only once the order is paid.
- **At most one purchase per workspace is open**, and a second page shows the same one. An order is cancelled or replaced only after the provider has confirmed that its page can no longer be paid (`void`). If it was paid already, it is applied, and no new one is made.
- **A purchase whose hour is over becomes `expired`,** in the same way: first the provider closes its page, and until it has confirmed that, the order stays `open`. A payment that still arrives for an expired order is checked with the provider. If it is real and **nothing has taken its place** (its period has not ended, and no newer order is open, paid or applied for it), it is applied like any other. Otherwise it is given back in full. It is never kept without anything for it.
- **What becomes of an order:** `open → paid → applied`. If nobody pays it ends as `failed`, `cancelled` or `expired`; a failed one can still be paid, on the page that *Pay now* opens. **Once paid it never goes back to `open`, and what it says is not rewritten.** An applied order becomes `disputed` when the bank takes the payment back, and from there `applied` again or `given_back`. `given_back` is also the end of a paid or applied order whose money went back, **all of it**. If only a part went back the order stays `applied`, with that amount in it.
- **Renewals are orders too: one per period, made by us before the period ends, never from a payment.** The provider's charge finds it by workspace and period. Whatever changes the number of seats meanwhile corrects the open renewal in the same transaction.
- **A workspace has one subscription at the provider.** A new one starts only after the old one was ended there (`end_now`).
- **A payment that finds its order neither open, nor failed or expired with nothing in its place, or its period paid, changes nothing.** It is given back, once (`give_back`, key: number of the payment), and we are told. The same payment reported again is not such a case: its number stands in the order already, and nothing happens.
- The server compares **net amount and currency**. Tax is added by the provider and is no difference. A real difference stops the activation and raises an alarm.
- **The provider is behind one trait** and is not chosen here. It must accept a key of ours against double requests, return our order number, sign its messages, list payments by day, show net and tax apart, close a page to pay, end a subscription at once and give a payment back. If one of these is missing, it is not taken.

```rust
trait PaymentProvider {
    async fn checkout(&self, order: &Order) -> Result<Url, PaymentError>;         // key: order id
    async fn change_seats(&self, order: &Order) -> Result<(), PaymentError>;      // key: order id
    async fn cancel_at_period_end(&self, id: &ProviderId, key: &Key) -> Result<(), PaymentError>;
    async fn void(&self, order: &Order) -> Result<Voided, PaymentError>;          // closed for good, or: it was paid
    async fn end_now(&self, id: &ProviderId, key: &Key) -> Result<(), PaymentError>;
    async fn give_back(&self, payment: &PaymentId, amount: Amount) -> Result<(), PaymentError>;   // key: number of the payment
    async fn state(&self, id: &ProviderId) -> Result<ProviderState, PaymentError>;
    async fn payments_of(&self, day: Date) -> Result<Vec<ProviderPayment>, PaymentError>;
    fn verify(&self, headers: &HeaderMap, raw_body: &[u8]) -> Result<ProviderEvent, PaymentError>;
}
```

- The provider keeps cards, invoices and taxes. BidCad never sees a card number.
- **Messages from the provider** are only a hint. The signature is checked over the raw bytes before anything is parsed, then a job asks `state()` and stores that. Two such jobs could overtake each other, so each takes a number from the subscription **before** it asks and stores its answer only if no younger number was given out meanwhile. How messages, orders and activation meet without anything happening twice is in §8.2.
- A `FakeProvider` with the same contract tests is used in development and in the tests.

### 8. Where things live

| Part | Holds |
|---|---|
| `crates/server-core` | Accounts, places, workspaces, drawings, companies, memberships, subscriptions, connection, relay. Traits for mail, payment, storage, clock, presence and messages between processes. No HTTP. |
| `apps/server` | HTTP routes, socket, `/mcp`, configuration, jobs. One process. |
| `crates/server-core/migrations` | Schema `bidcad`, roles, policies, the functions of §4.1 in the files `*_rules.sql`. |
| `crates/server-core/permissions.json` | §4.4. |
| `crates/mcp/web-tools.json` | §5.6. |
| `crates/web-protocol` | New and small: the messages of `/ws/place` and the types of the API, generated for TypeScript. Depends on no other crate of ours. |
| `packages/api-client` | Types from the OpenAPI document, place proof, socket, uploader. |
| `packages/engine-client` | Journal per drawing, sealed. The engine for opening (§3.7). Runs the calls of the AI in the engine. |
| `packages/workbench` | Pages and notices. |

#### 8.1 Tables, routes, messages

**Tables** (all with `created_at`; † = `tenant_id` and row security):

| Table | Columns that matter |
|---|---|
| `accounts` | id, mail (unique without case), mail_confirmed_at, password_hash, name, locale, country, state, leak_by_mail_at, vault_salt, **epoch** |
| `known_browsers` | hash, account_id, since, usual_from, epoch, failures, struck_at |
| `new_browser_opens` | account_id, drawing_id (unique together), opened_at (§1) |
| `mail_tokens` | hash, account_id, purpose, payload, epoch, expires_at, used_at |
| `mail_outbox` | id, recipient, template, fields (empty once it is over), attempts, next_at, sent_at, given_up_at |
| `guess_counters` | subject (HMAC of account or network), window_start, failures |
| `login_tickets` | hash, account_id, stage, public_key, expected_session, epoch, expires_at, used_at |
| `sessions` | id, account_id, cookie_hash, public_key, binding, chain_hash, recent_proofs (8), networks (3), browser, system, last_seen_at, last_active_at, job (number, kind, **began_at**, done, of), ai_page_at, ended_at, end_reason |
| `action_keys` | actor, key (unique together), operation, fingerprint, answer, expires_at (§8.2) |
| `tenants` (row security by its own id) | id, kind (`person`, `company`), name, storage_used (for our list, never a quota, §3.6) |
| `storage_growth` | account_id, hour (unique together), bytes (§3.6: growth, turns, the last 10 %) |
| `memberships` † | tenant_id, account_id, role, ended_at; unique while not ended; one `owner` per workspace |
| `seats` † | id, tenant_id, account_id, order_id, last_given_to, last_given_at, ends_at |
| `invites` † | hash, tenant_id, seat_id (may be empty), mail, role, **invited_by**, expires_at, accepted_at, void_at |
| `subscriptions` † | tenant_id, status, price_id, seats, period_start, period_end, cancelled_at, failed_at, provider, provider_id, asking_no |
| `payment_orders` † | id, purpose (`first`, `seats`, `renewal`), seats, net_cents, currency, **period_start, period_end, payable_until**, state (`open`, `paid`, `applied`, `failed`, `cancelled`, `expired`, `disputed`, `given_back`; it begins `open` and never comes back to it, and from the step that pays it on it is not rewritten), provider_payment (unique), bill address, tax_cents, total_cents, given_back_cents; no two periods of a workspace overlap where purpose in (`first`, `renewal`) and state in (`open`, `paid`, `applied`); one open purchase per workspace |
| `accepted_texts` † | account_id, tenant_id, order_id, text, version, locale, accepted_at. Only added to |
| `payment_reminders` † | tenant_id, period_end, kind (`renewal`, `new_price`), days_before (unique together), account_id, mail_id, sent_at |
| `drawing_rights` | status, relation, seat, action: copy of §4.4 |
| `oauth_clients` | id, name, redirect_uris, fetched_at |
| `oauth_requests` | id, client_id, redirect_uri, challenge, resource, state, epoch, expires_at; set by *Allow*: account_id, session_id, code_hash, used_at |
| `ai_connections` | id, account_id (unique while not revoked), client_id, active_session, last_used_at, revoked_at, reason |
| `ai_tokens` | hash, connection_id, kind, parent_id, first_used_at, dead, expires_at |
| `drawings` † | id, name, **holder_id**, **holder_from_seq**, created_by, head_seq, head_step, **head_digest**, deleted_at |
| `drawing_leases` † | drawing_id (unique), account_id, session_id, tab, pen_hash, state, closes_at |
| `drawing_ops` † | drawing_id, seq (unique together), step, format, before, after, command, label, author, ai (which connection, or empty), journal, position (unique together), body, made_at |
| `drawing_history` † | drawing_id, from_seq, to_seq, from_step, to_step, blob_id (one block of records, §3.6) |
| `drawing_versions` † | id, drawing_id, at_seq, at_step, kind (`start`, `mark`, `between`, `separate`, `before_ai`, `hand_over`), rank, format, blob_id, drawing_digest, checked_at, author, session_id, ai, owner_only (§6, S4) |
| `version_files` † | version_id, path, blob_id |
| `uploads` † | id, drawing_id, session_id, at_seq, named (reference, sizes, digests), ticket_hash, finish_by, state |
| `blobs` † | id, drawing_id, sha256 of the bytes as stored (counted by the server, unique within the drawing), size, unpacked_sha256 and unpacked_size (named by the browser), base_id (empty: whole), key |
| `audit_log` † | kind (`people`, `drawings`, `account`, `support`), actor, person, drawing_id, ai, action, outcome, count, reason |

**Columns that later migrations add:** `accounts.new_password_since` (§1, P15.3); `accounts.closed_at`, `accounts.emptied_at`, `tenants.closed_at`, `memberships.name` (§6.1, P15.20b); `drawing_versions.name` (§3.2, P15.5b); `payment_orders.keep` (§6, P15.11). `mail_tokens.expires_at` of a recovery is written again when the mail is sent (§1, P15.3). The policy of `audit_log` lets everybody read the lines about themselves and those of our help on a drawing they hold (`account.activity`, P15.20b).

**Addresses of the pages** (decided 2026-12-25). Pages have no workspace in their address, except those that belong to a company. Which workspace is meant is chosen above the list of drawings and remembered in this browser.

| Address | Page |
|---|---|
| `/` | Not logged in: log in. Otherwise the drawings |
| `/sign-up`, `/log-in`, `/confirm`, `/recover`, `/invite` | As their names say. The secret of a link stands behind `#` |
| `/drawings`, `/drawings/bin` | The list, and the bin |
| `/d/{drawing}`, `/d/{drawing}/history` | A drawing. The page asks for it in the chosen workspace first, then in the others this person belongs to |
| `/account` | Account, places, *My data*, *Create a company*, *Delete my account* |
| `/account/subscription`, `/account/subscription/buy` | What is paid, *Pay now*, *Stop renewal*; and the page to buy. For somebody who pays for two workspaces one stands below the other; links in mails name theirs with `?w=` |
| `/account/ai` | *Your AI* |
| `/account/activity` | What happened in the account, and each time we opened a drawing |
| `/w/{workspace}/people`, `/w/{workspace}/activity` | A company: people, seats, invitations, waiting drawings, closing it; and its log |
| `/terms`, `/privacy`, `/rules`, `/customer-data` | The legal texts, also without an account |

**Routes** under `/api/v1` (`w` = `/w/{workspace}`):

| Group | Routes |
|---|---|
| Account | `POST /auth/signup`, `/auth/confirm`, `/auth/login`, `/auth/login/confirm`, `/auth/login/cancel`, `/auth/logout`, `/auth/recover`, `/auth/reset`, `/auth/not-me`; `/auth/mail-undo`; `GET, PATCH, DELETE /account`; `GET /account/places`, `/account/activity`; `POST /account/data` (the password is in the content), `/account/password`, `/account/mail`, `/account/terms` |
| Place | `POST /place/proof`, `GET /place`, socket `/ws/place` |
| Drawings | `GET, POST w/drawings`; `GET, PATCH, DELETE w/drawings/{id}`; `POST …/restore`; `GET, POST …/ops`; `GET …/history?step=`; `GET …/versions`; `PATCH …/versions/{v}` (its name); `GET …/versions/{v}/content`, `/files/{path}`; `POST …/uploads`; `PUT …/uploads/{u}/{part}`; `POST …/uploads/{u}/finish` |
| Company | `POST /companies`; `GET, PATCH, DELETE w/company`; `POST w/leave`; `w/people`, `w/people/{p}/leave`, `/role`; `w/invites`, `w/seats`, `w/seats/{s}/give-up`; `GET w/waiting`, `POST w/hand-over`; `GET w/log`; `POST /invites/accept` |
| Subscription | `GET w/subscription`; `POST w/orders/first`, `/seats`, `w/orders/{id}/pay`; `GET w/orders/{id}`; `POST w/subscription/cancel`; `POST /payments/{provider}/events` |
| AI | `GET /ai`, `POST /ai/start` ("Your AI" was opened), `POST /ai/activate`, `DELETE /ai`, `POST /ai/requests` (checks what the AI asked for), `/ai/requests/{id}/allow`, `/deny`; `/oauth/authorize` (page), `/oauth/token`, `/oauth/revoke`; `/mcp`; the two `/.well-known/` documents |
| Program | `GET /assets/{frame, app, use}/…` (§4.2) |

A small picture of a drawing for the list is a file of its version, not a route of its own.

**Messages on `/ws/place`** (JSON with a field `t`; types in `crates/web-protocol`, generated for TypeScript):

| Tab to server | Server to tab |
|---|---|
| `hello {proof, tab, build}` | `welcome {session, build, idle_hours}` |
| `pen.take {drawing}`, `pen.back {drawing, head}` | `pen.given {drawing, pen, head}`, `pen.busy {drawing, who}`, `pen.asked {drawing}`, `drawing.changed {drawing, head}`, `drawing.gone {drawing}` |
| | `place.asked {browser, system}`, `place.ended {reason, browser, system, at, append_until, upload_until}` |
| `ai.here {drawing}` | `ai.asked`, `ai.state` |
| `ai.taken {call}`, `ai.progress {call, …}`, `ai.result {call, …}`, one binary message per picture | `ai.call {call, tool, args, drawing, deadline}`, `ai.cancel {call}` |
| | `rights.changed {workspace, why}` (§4.4), `app.updated {build}`, `notice {…}` |

A tab that says nothing valid within 5 s is disconnected. The socket carries no drawing data; that goes over HTTP, where size, retry and progress are simple.

#### 8.2 Nothing happens twice (R-88)

**One mechanism.** The browser makes a key (random, 128 bits) for each **action of the person**: when a question or a form appears, not when the button is pressed. A second click, a repeated request after a lost answer and a reloaded page send the same key (`Idempotency-Key`). On the server there is one way to do such an action:

```sql
insert into action_keys (actor, key, operation, fingerprint) values (...) on conflict do nothing;
-- one row:  the first time. Do it, store the answer in the row, commit. Key, effect and answer in ONE transaction.
-- no row:   it was done before. Same fingerprint: the stored answer again. Another one: 422.
```

- `fingerprint` is a keyed sum (HMAC-SHA-256, with a key made from the journals secret, [ADR-0011 §7](0011-hosting.md#7-secrets)) of operation, path and content, **without the fields that hold a password**. So nothing that comes from a password stands in this table. The same key with another content is a mistake of the program and changes nothing. Because a changed password would not be noticed, the page makes a new key as soon as a password is typed anew.
- **Two equal requests at the same moment:** the second insert waits until the first transaction ends; PostgreSQL does that for a unique value by itself. Then it finds the stored answer, or it goes ahead if the first one failed. There is no state "in progress" that could remain after a crash. A wait of more than 10 s is answered with 409 and "try again", with the same key.
- Whether the person may do this is checked **before** the stored answer is given, so a former member gets nothing by repeating.
- Keys live **7 days**, far longer than any repeat of a browser. Answers are small and contain no secret.
- `TenantTx::once(key, …)` is the only way to a writing transaction for these operations, so forgetting it does not compile. A test compares the OpenAPI document with `permissions.json`: a changing operation without `once` needs a written reason.

| Operation | Key | What a repeat would do without it |
|---|---|---|
| Buy, change seats, cancel | of the person's action; the **order** is the key towards the provider | Charge twice |
| Renewal | workspace and period, which never overlap in `payment_orders` | Move the period twice |
| Giving a payment back | number of the payment | Give it back twice |
| Message of the provider | its event number, actor `provider` | Handle it twice |
| Create or copy a drawing, sign up, company | of the action | Two of them |
| Upload | of the action for `begin`; the ticket for `finish`; a part sent twice is the same part | Two versions |
| Bin, restore | of the action | A late second "delete" would delete what was just restored |
| Somebody leaves, passing on, invitation, seat, role | of the action | Two seats, two mails |
| Closing a company, deleting an account | of the action; afterwards what is due is seen in the rows themselves (§6.1) | Two mails |
| Mails | written in the same transaction, sent with their own number | Two mails only if the mail service took one and did not say so |
| AI call that draws | number of the call. The tab writes it **with the record** in its journal and never runs a number again | Draw twice |
| Records (`append`) | journal and position, unique in `drawing_ops`: the same idea without a second row for every batch | Draw twice |

An AI that repeats a call itself sends a new number. After a normal answer that is a new wish and runs. Only after an answer that got lost (`may-have-run`) the tab compares: the same tool with the same content in the next 10 minutes gets the result of the first time, with "this had already been done".

**Paying, walked through.** An order goes `open → paid → applied`. When its hour is over it is `expired`; a payment that comes late still makes it `paid` if the period is free. `apply_order` locks its row and does everything in one transaction. If this same payment was applied already, nothing happens. If the order still waits for it, it gives seats and period and sets `applied`. In every other case the payment is one too many and goes back (§7). Whoever learns of a payment calls it: the page after returning, the message, and the comparison.

| Case | What happens |
|---|---|
| **Double click on Pay**, or two pages open | Same key: one order. Two pages have two keys, but only one purchase per workspace can be open, so both show the same. The provider gets the order number as its key: one charge |
| **An old page, whose order was replaced** | It was closed at the provider (`void`) before the new order was made |
| **Paid at the end of the hour, and we learn of it after the order has expired** | Asked at the provider, then applied if nothing has taken its place, otherwise given back in full (§7) |
| **Renewal stopped, and the provider charges all the same** | Our note counts: given back in full, and the provider is told again (§7) |
| **A failed payment, a new purchase, and then the old subscription charges after all** | The old subscription was ended (`end_now`) before the new one began. A charge that was under way finds its period paid and is given back |
| **Paid, but our server was down when the message came** | The order was stored **before** we asked the provider. Every 5 minutes a job asks for each `open` order that is older than 2 minutes, also right after a start. The provider's own repeats help, but nothing depends on them |
| **The message comes twice** | The second finds its number in `action_keys`: 200, and nothing happens |
| **It comes late, or before the answer to our request for payment** | It names our order, which exists. The job asks the provider for the state of today, so an old message cannot turn anything back |
| **Charged but not activated** | The two rows above. What slips through both is found by the daily comparison, which applies the order and tells us |
| **Activated but not charged** | Cannot come from our side, because only `apply_order` activates and asks first. If the provider takes a payment back, the comparison finds a period without a payment: `payment_failed` with its 7 days, not a door slammed shut, and an alarm |
| **Charged twice all the same** | The second payment finds its order or its period paid. It is given back once, and we are told. The comparison finds what slipped through |

**The daily comparison** takes the provider's payments of the last 35 days that were not given back and every active period and expects a one-to-one match of order, net amount and currency. Each difference is either repaired by `apply_order` or lies in a list for us, never both silently.

#### 8.3 Redis or not

**Not now. PostgreSQL is enough for one server**, and one thing less to run, secure and pay for.

| What it is usually taken for | Here |
|---|---|
| Sessions, keys against doubles, counters for logins | PostgreSQL. They must be in the same transaction as their effect; a second store would open exactly the gap that R-88 closes |
| Jobs | PostgreSQL (`for update skip locked`) |
| Who is present, calls of an AI under way | Memory of the one process. They may be lost at a restart: tabs connect again |
| Cache | None needed. Heavy things are files the browser keeps |
| Memory | 0.1 to 0.5 GB more on a machine shared with 49 containers |

**What would make it necessary**, measured in P15.13 and later in operation. *First step:* memory or processor stand at 70 % of BidCad's share (§8.6) for long, or answers get slow. Then the owner decides, with the figures, about a server of its own, still without Redis. *Second step:* that one is not enough, or updates must not interrupt anybody: a second process. Its way of talking is not Redis either but `LISTEN/NOTIFY` for signals (it holds up to 8,000 bytes, enough for "drawing X has grown"), and passing a call directly to the process that has the tab. *Third step:* that is measured as the limit. Only then does a store in memory come in. Then Valkey rather than Redis: since version 8 Redis is offered under licences that our policy (ADR-0003) does not take without a lawyer.

**What the code must do now** so that this stays easy: two small traits, `Presence` (who is connected, and at which process) and `Bus` (send this to that session), with one implementation in memory; a number for each process in both; nothing in memory that may not be lost; no lock that lives only in the process. A test starts two processes against one database and checks that the guarantees of §2, §3 and §8.2 hold, even though the second cannot relay yet.

#### 8.4 A service in front, such as Cloudflare, or not

**Not in the way of the drawings; prepared as a switch for an attack.** The visitor reaches the reverse proxy that already serves this machine (R-91), and BidCad stands behind it. That proxy holds the certificate, passes sockets on, does not collect the answers of `/mcp` before sending them, lets bodies of 32 MB through, closes nothing that was silent for less than 60 s, **throws away a header with an address that the visitor sent**, and has a **limit of connections for BidCad's name** of its own, so that the other products always get theirs. P15.19 checks these seven things on the real one.

| Question | Finding (documentation read on 2026-12-24) |
|---|---|
| What it can read | **Everything.** Encryption ends there and starts anew: passwords, cookies, drawings, what the AI reads. For confidential plans that is one more company that must be trusted and named to the customer (R-64). This decides it |
| TLS | We have it without them |
| Protection against floods | Real and unlimited, also on the free plan. The one strong reason in favour, more so because a flood against BidCad would hit the other products on the machine too. P15.19 finds out what the hosting company holds off |
| Delivery of the engine | 5.1 MB compressed, once per release and browser, then kept by the browser. For 300 people and a release a week about 1.5 GB a week. Not worth a service. `.wasm` is not kept there without an extra rule either, and `app` and `use` must not be, because the server decides who gets them (§4.2) |
| Uploads | At most 100 MB per request on the free plan. Ours go in parts of at most 32 MB, so it would fit |
| Long answers for the AI | Cut off after 125 s without a byte. Our signs of life every 15 s fit |
| Sockets | Allowed on every plan, but may be cut when they restart servers. Our tabs connect again |
| Address of the visitor | Arrives in a header, and only a connection that is proven to come from them may be believed. Needed for §1 and §2.1 |
| Terms | On the lower plans they may limit customers who serve a disproportionate share of large files |
| Programs that are not browsers | Its protection against robots may stop AI programs that call `/mcp`; an exception would be needed |
| Cost | Free plan possible. The cost is the first row |

**When it comes in:** a flood that the hosting company does not hold off. The attacker knows our address by then, so it needs a **second address**, and the old one must stop answering for BidCad. Then the name is switched over, the notice in the privacy text (P15.20) applies, and it is switched back afterwards. **What must be true now:** the program believes a header with the visitor's address only from the one proxy named in `BIDCAD_TRUSTED_PROXY`; uploads go in parts; nothing is silent for more than 15 s; sockets connect again; and the switch is rehearsed once before the opening.

#### 8.5 The server does nothing in 2D or 3D (R-90)

**Never on the server:** drawing, renders, 3D, video, plotting, exports, conversions between formats, small pictures for the list (the browser makes them with the version), reading DWG, DXF or PDF, applying records, packing versions, an engine for the commands of an AI, an AI. By hand or through an AI makes no difference. What the server does with a file is count, hash, copy, and unpack or join bytes in the two cases of §3.6.

**It cannot, because it does not have the means.** The test `server_has_no_engine` fails in the gate as soon as one of these is no longer true:

1. **No code for it.** `apps/server` and `crates/server-core` depend on `crates/web-protocol` and on no other crate of ours, not even through a third one, and on none of a list of foreign ones for pictures, PDF, drawings, video and graphics cards. `cargo xtask layers` reads the whole tree.
2. **No helper.** The server starts no other program: `Command` of the standard library and of `tokio` is forbidden in both crates (clippy, `disallowed-types`), and the delivered image contains one program and no tools.
3. **No way in.** Every route of the API document that hands out a file is in a list with the words "as stored", and the test sends each kind of file in and gets the same bytes back.

Therefore the messages of the socket do not live in `crates/protocol` and the tools are read from the file and not from `crates/mcp`: both carry the engine with them.

**DWG is read and written in the browser** (R-74), as a module of its own in a worker of its own, like §3.7: a hostile file ends that worker and nothing else. P15.14a is trying this now. **There is no conversion on the server, not even as a reserve.** If P15.14a shows that it is impossible in the browser, that would be the **single exception to R-90 and needs the owner's word**. What it would then have to be is written here so that nobody improvises: one child process per file under a system user of its own without access to any file, network, secret or database; the file goes in and the result comes out through pipes; 60 s and 1 GB; one at a time, workspaces taking turns, one waiting for each.

#### 8.6 BidCad's share of the machine

The machine is shared, so BidCad gets a fixed share that the system enforces, and the others are safe from it. Numbers for the start, from the plan of resources: **3 GB of memory, 1.5 cores, 40 GB of disk, a database of its own**. They are configuration. P15.23b corrects them by simulating 100, 500 and 1,000 people.

| | Share | When it is reached |
|---|---|---|
| **Memory of the program** | 0.7 GB working, 1 GB hard | At 0.7 GB: bodies of AI calls and uploads are not read until there is room, so the senders wait, and new tabs get 503 with a time to try again. At 1 GB the system ends and restarts it; tabs connect again, nothing saved is lost |
| **Memory of PostgreSQL** | 2 GB, an instance of its own | It is set up to stay below |
| **Processor** | 1.5 cores together, 1 for the program, 0.5 for PostgreSQL | Everything takes longer, in the order below |
| **Sockets** | 1,000 | The cookie of a live session is checked before the connection is accepted, and connections count per account from then on. When all are taken, the account with the most loses first what has not shown its proof, then its oldest tab without a pen; that tab connects again when it comes to the front. So everybody always gets a first one, up to 1,000 accounts at once |
| **Calls of AIs open at once** | 256 of one account, 2,000 of all | §5.5. For memory and connections, not a limit of speed |
| **Connections to the database** | 26: 15 content, 5 accounts, 3 AI, 3 jobs | Wait up to 5 s, then 503 |
| **Password hashes** | 2 at once, 128 MB | Two lines of 16, one place per account (§1), then 503 |
| **Uploads at once** | 32, at most 4 of one account, account by account, streamed in pieces of 1 MB | The next one waits; the work is safe in the browser |
| **Jobs on files** (§3.6: check before removing, blocks, joining after a hand-over) | 1 at a time, 300 MB inside the share, hand-overs first, then account by account | They take longer; until then nothing is removed |
| **Disk** | 40 GB: 10 for PostgreSQL, 30 for files, to be corrected by P15.23a | At 60 % an alarm. Above 80 % small senders first. In the last 10 % only the account that filled most waits (§3.6). **Everybody else saves on** |

**Who waits first when it gets tight:** jobs, then AI calls, then downloads of old versions, then uploads of snapshots, then new logins. **Last of all: records of what somebody just drew, and payments.** An overloaded server therefore shows itself as "Saving" that takes longer, never as lost work: the uploader collects records for up to 5 s instead of 1, and drawing goes on because it runs in the browser.

- A restart loses nothing: sessions, pens and connections are in the database, tabs connect again with a random delay, and calls of an AI in progress end as `may-have-run`.
- One process in the first version (§8.3). The guarantees are in the database and hold with more.
- **One machine is one risk.** When it stops, open tabs draw on for up to 12 hours, but nobody can log in. When its disk dies, everything is lost (§8.7).

#### 8.7 No copy outside the machine for now (R-95)

**The owner decided on 2026-12-24 that it is planned and not done now.** Nothing in the first version waits for it, counts on it or tests it.

**What that means, in plain words.** If the disk dies, or if somebody breaks into the machine and deletes, **everything of everybody is gone**: the drawings and their history, the accounts, the companies, and who has paid. Everybody would have to sign up again. What is still in the browsers is little, because a browser drops a record as soon as the server has it. "Everything is saved" means: on our disk. The terms (P15.20) say this before anybody pays. Three things cost nothing and are done:

- The order at the payment provider also carries the workspace and the mail address of who pays (§7), so who has paid can be put together again from there. **It is also the only list by which customers can be reached after a total loss.**
- **Once a day the database is copied on the same machine**, and once a week such a copy is restored into a throwaway database and counted. The two newest are kept. This is against mistakes of our own, such as a wrong command; the files need no copy for that, because they are never written over and go only 30 days after they were marked. How it is done: [ADR-0011 §4.6](0011-hosting.md#46-the-daily-copy-of-the-database).
- The same is done before a change of the database structure.

**Against a dead disk or a thief on the machine none of the three brings a drawing back.** Copies on the same machine are not the copy of R-95, and no text may sound as if they were.

**The design for later (P15.19b).** All the time, encrypted, and a dead disk then costs about one minute at most:

- **Database:** a full copy from time to time and its log at the latest once a minute; PostgreSQL has this built in. **Files** never change once written, so each is copied when it is new. From then on nothing is removed before what takes its place is outside. Old versions can move to a storage outside to make room; there they exist twice and are encrypted too.
- **The key that opens a copy is not on the machine.** The machine may add copies but not delete or overwrite them, so whoever breaks in cannot destroy them.
- **A restore is tested every month** on another computer, which is wiped afterwards, because it held everything of everybody: a browser opens a sample of drawings and compares their digests. A test that failed or did not happen is an alarm.
- **A copy that is stuck** alarms after 5 minutes. PostgreSQL keeps its log until it was fetched, so the waiting log has a ceiling, and above it a new full copy starts.
- **After a real restore** all sessions and all activations of an AI end, because something ended in the lost minute could be valid again, and the comparison with the payment provider runs at once. Browsers then keep confirmed records for one hour more; one that knows more steps than the server sends them as a separate version (§3.4).

### 9. Threats

#### 9.1 The three cases that matter most

**First: somebody leaves the company** (the step of §6).

| Step | What happens | Where |
|---|---|---|
| 1 | One transaction ends membership and seat, takes the drawings from them, voids their open invitations, ends the live session, stops the AI, and closes the pen with 5 seconds to append. It happens completely or not at all | §6, §2.3 |
| 2 | Work confirmed in the last second is still sent and lands in the **company's** drawing; one upload that had begun ends as a separate version. After that the database refuses everything | §3.3 |
| 3 | The open tab gets `place.ended`: the drawing leaves the screen, the local copies of this workspace, finished files too, and their key are deleted | §2.3, §3.5 |
| 4 | Their AI gets "BidCad is not open" at the next call. If they log in again, only their personal workspace is there; every id of the company gives the same 404 as an invented one | §4.2, §5.3 |
| 5 | The computer was off or without network at that moment: it learns it at the first contact. Work made there is refused, and the server no longer hands out the key of that workspace | §3.4, §6 |
| 6 | The seat is free, for a different person if the last change was 30 days ago or more. The drawings are with whom the owner named, or wait with the owner | §6 |
| 7 | An administrator gives the seat back, takes over the mailbox and becomes that person: they find an empty list | §6 |

*What stays:* what they downloaded before; what a computer without network still shows, 12 hours at most with our client; and that whoever controls the mailbox of a person who is **still active** can become that person by *Forgot password*. The person gets the notice, and the owner sees it in the log.

**Second: a borrowed password.** One person pays, and gives the password to a second one.

| Step | What happens | Where |
|---|---|---|
| 1 | The second logs in from another computer. BidCad does not let them in; it says the account is open in Firefox on Windows since 9:12 | §2.2 |
| 2 | The first one sees at that moment that somebody is logging in, and gets a mail because the browser is new | §1, §2.2 |
| 3 | The second confirms. In the same transaction the first is out, everything saved, and their AI stops | §2.2 |
| 4 | The first logs in again, and the second is out. They throw each other out all day; both never work at once | §2 |
| 5 | Copying the cookie does not work; copying the whole browser profile and using it at the same time ends both within minutes; ten computers with cookie and pass cannot write | §2.1, §3.3 |
| 6 | It was not lent but **stolen**: *It was not me* at the usual browser puts the younger one out and keeps every younger one out for 24 hours. Until then the thief could open 30 drawings, then one a minute, with however many new browsers, and change nothing about the account | §1 |

*What stays:* using it **in turns** (one in the morning, one in the evening), and each drawing without network while another is logged in. It is counted and shown, not prevented. And a thief with the password sees drawings until the owner reacts: accepted with R-67 and R-83.

**Third: one AI connection used by ten people.** Three ways to try it:

| Way | What happens | Where |
|---|---|---|
| All ten add the address to their own AI | Each has to log in, which takes the place from the one before, and each new AI replaces the old one. One is connected at any time | §2.2, §5.3 |
| The token is copied to ten computers | Each copy has to renew it. As soon as one shows an old value or a dead sibling, the permission is revoked for all. In the 10 minutes until then the calls go one after another into the same drawing | §5.3 |
| One program holds the token and serves ten people | It looks like one AI, and **we cannot tell**. What they get: one call after the other, only in the one drawing that one logged-in person has in front, all visible to that person. Another drawing needs that person to open it and choose it | §5.3, §5.5 |

*What stays:* the third way, at one desk and one drawing at a time. The ten do get the content of that drawing: `query_entities` gives its geometry in pages. It is what a download would give them too. No limit per hour is set against it (R-87).

#### 9.2 All threats

| Attacker | Way in | Defence | Proof (test) |
|---|---|---|---|
| Ten people, one seat | Same password on ten computers | One live session, confirm, AI tied to it (§2, §5.3) | `ten_logins_one_live`: ten confirms in parallel leave one session, nine get 409 |
| Same, with one session | Cookie and pass handed round | Socket and pen need the key, one network (§2.1, §3.3) | `pass_alone_gets_no_pen`, `other_network_needs_proof` |
| Same, with one AI connection | Token given to others | One connection, one call after the other, visible to the person, rotation finds copies (§9.1) | `patient_refresh_copy_is_found`, `calls_need_live_session` |
| Thief of a cookie | Extension, log, backup | Key and pass (§2.1) | `cookie_alone_is_refused` for every route |
| Copied browser profile | Backup of the disk | Number of its own for each proof | `patient_copy_is_found`; use in turns stays open |
| Thief of a refresh token | File of the AI client | Rotation with siblings, activation by a click, audience, one drawing | `patient_refresh_copy_is_found`, `token_without_activation_does_nothing` |
| Drawing that instructs the AI | Text, block names, attributes | Reach of §5.7, the version before | `hostile_drawing`: a scripted AI that obeys every text in it reaches nothing else |
| Drawing that attacks the engine | Crafted records and versions | Nothing in them is executed; checked like a file, in a worker of its own (§3.7) | `crafted_record_reaches_nothing`, `broken_record_opens_last_good` |
| Web page on the person's computer | DNS rebinding, wrong `Origin`, forged request, stolen double click | `Host` and `Origin` checked, `SameSite=Strict`, pass header, no cookie on `/mcp`, one second before *Allow* | `foreign_origin_is_403`, `foreign_host_is_refused` on API, socket and `/mcp`, `early_click_does_nothing` |
| Curious customer | Guessing or collecting ids | Two walls, same 404 (§4) | The isolation table of §4.3 |
| Curious colleague or administrator | An id, a changed request, a detour by seats or invitations | The wall in the database, no holder after leaving (§4.1, §6) | `wall_inside_company`, `returned_seat_brings_no_drawings` |
| Former employee | Open tab, AI, late offline work, slow upload | One transaction, key of the workspace gone (§6) | `leaving_ends_everything`, `slow_snapshot_after_leaving` |
| Someone who knows the password | Logs in and confirms | Notice at the usual place and by mail, *It was not me*, a new browser is slow with much and cannot take over (§1). **Remains:** they are in until the owner reacts, and after 24 hours without a reaction their browser counts as usual (finding 11) | `not_me_puts_younger_browser_out`, `new_browser_cannot_take_over`, `second_new_browser_gets_no_new_thirty` |
| Guesser, or somebody who wants to stop us | Many tries, many addresses, many sockets, many open calls | Budgets, stop checking, no lock; every line and every ceiling is shared out by account (§1, §5.5, §8.6) | `known_browser_logs_in_under_attack`, and those of finding 20 |
| Fake AI client | Name and address of a known one | Both hosts shown, exact redirect, `client_id` equal to its address, PKCE, code used once within 60 s | `redirect_host_is_shown`, `redirect_mismatch`, `code_twice_revokes` |
| Fake metadata document | Address inside the network of the server, where 49 other containers live | Public addresses only, connected to the checked one, no redirects | `metadata_fetch_blocks_private_addresses` |
| Customer who wants to pay less | Changed amount or period in the request, paying the small one of two orders, or an order of the last day in the next period | The server makes the order, for one period and one hour, and each payment pays only its own (§7) | `changed_amount_is_refused`, `second_checkout_pays_only_itself`, `order_does_not_outlive_its_period` |
| Customer who stopped paying | A changed client | Server and database give no more than `look` (§4.4). **Remains:** what they do with their copy on their computer | `lapsed_client_cannot_save_or_use`, `engine_refuses_without_right` |
| Fake payment message | Public route | Signature over raw bytes, unique number, state asked from the provider | `unsigned_repeated_reordered_events` |
| Hostile drawing or DWG file | Shared inside a company | Never read on the server; in the browser a worker of its own and the engine's rules for hostile input (ADR-0005) | Existing fuzz corpus, corpus of broken DWG files |
| Script in our page | A dependency, a name shown as HTML | Strict content security policy without inline scripts (only `wasm-unsafe-eval` for the engine), `frame-ancestors 'none'`, no third-party scripts. Later one more wall: Trusted Types (§11) | Header test, browser test that injects markup in every name |
| Customer with a prepared file | A few KB that unpack into gigabytes | The size after unpacking is named and at most 256 MB, and everybody who unpacks stops hard at it (§3.6) | `small_file_cannot_grow_huge` |
| Customer who stores without end | Uploads or records all day | Rows leave the database, turns by account, we are told within minutes, the last 10 % are not for them. **Accepted:** it costs us room until we have looked (§3.6) | `records_without_mark_leave_the_database`, `one_account_cannot_stop_saving_of_others` |
| Power cut in the wrong second | Files still in memory, rows already gone | A file counts only when it is on the disk (§3.6) | `power_cut_after_each_step` |
| Dead disk, or somebody who breaks in and deletes | The one machine | **Open** (R-95): everything of everybody is lost. §8.7 says it in plain words, and so do the terms | none |
| Another product on the same machine | A container that was taken over reaches our database or files | Own user, own instance of PostgreSQL that listens only for BidCad, files readable by BidCad alone, secrets outside the repository | Checked in P15.19, part of §9.4 |
| **The computer that builds and delivers BidCad** | Somebody took it over, or a tool on it was replaced. What it delivers **is** BidCad, and it reads everything | A key that can only deliver, not open a shell. The sum is compared on the machine; that shows only that nothing changed on the way. A second build from the same commit, made elsewhere, is compared as soon as a build can be repeated exactly (ADR-0011 §4.1). **Remains:** it cannot be counted on today, and until then whoever has this computer delivers what they like | `delivery_key_opens_no_shell`, on the test system; `second_build_is_the_same`, later |
| Reader of logs | Tokens, mails | Only hashes stored, tokens behind `#`, no content in logs | `logs_hold_no_secret` over the whole test run |

#### 9.3 Order of the walls

A single mistake must not be enough. For drawings: `Access` in the server, then row security, then ids that cannot be guessed. For writing: the pen, then the functions of the database. For the AI: permission, activation, allow-list in the server, the same list again in the tab, the version before. The tests of §4.3 switch one wall off and check that the next one holds.

#### 9.4 What must be true before the first confidential plan is stored

1. Every finding of §9.5 is closed, and its test was seen to **fail** when its defence is taken out.
2. The wall inside a company holds in SQL alone, without the server.
3. The terms say in plain words what is lost with the disk, because there is no copy outside (R-95, §8.7, P15.20).
4. It is written down who at BidCad may open a customer's drawing, when, and that each time is in a log the customer can see (P15.20).
5. There are alarms, a plan for a leak, one command that ends all sessions at once, and terms, export and deletion of an account (P15.19, P15.20).
6. A reviewer who **built none of it** attacked the following on the test system, and tried the fixes again **themselves** (P15.16). It is done by us (R-98): each part by a reviewer of its own who starts from this record and the source and not from what the builders say, and a second one repeats the parts on isolation, sign-in for AI programs and place:

| Part | What to look for | Why by somebody else than the builder |
|---|---|---|
| The functions and policies of the database (§4.1), as two customers, all roles and a former member | Every route and socket message with foreign ids, roles and policies | The most expensive failure of all |
| Sign-in for AI programs (§5.2, §5.3) | Redirects, codes, renewal, fetching of foreign metadata, replacing a connection | Self-made sign-in is where experienced teams still make mistakes |
| Place, proof and take-over (§2) | The rule for `chain` and number, races, what an ended session can still do | It is our own design, not a standard |
| What the AI and a record can reach (§3.7, §5.5 to §5.7) | A way around the lists, nested commands, hostile records and versions, hostile drawings against real AI programs | Attacks change faster than our list |
| The web page | Script smuggled in through names, texts, DXF content; security policy; what lies in the browser | A script in the page passes every other wall |
| Payments and leaving (§6 to §8.2) | Forged or repeated messages, two administrators at once | Money and access |
| The machine (§8.6) | What the neighbours can reach | It is shared |

They get the test system (§10, S10) with two companies and a private person, this record and the source. The sign-in, the place and the isolation are reviewed again whenever they change in substance.

#### 9.5 The findings of the two security reviews, one by one

*Reviewer* means the cure proposed there; *other* means a different one, with the reason. The second review tried the cures of the first and found 11, 15 and 16 not closed; 20, 21, 23 and 25 close them. It accepted 18 and 19 as described.

| # | Finding | Closed by | Test |
|---|---|---|---|
| 1 | A patient copy of a profile or a token is never found; honest sessions end by late repeats | *Reviewer.* A number of its own for each proof, written to disk first; the signature checked before `chain`; siblings for refresh tokens (§2.1, §5.3) | `patient_copy_is_found`, `late_duplicate_proof_is_harmless`, `power_cut_after_proof`, `cookie_alone_cannot_end_a_session`, `patient_refresh_copy_is_found` |
| 2 | Ten people share one live session | *Other.* The proposed "one drawing per session, by the tab in front" would have been felt and is against R-84. Instead the **socket** needs the key and gives out the pen, which follows the work unseen. The ten have cookie and pass, no key: no pen, and from another network not even reading. Remains: a program in the first browser that signs for all; found by the daily query (§3.3) | `pass_alone_gets_no_pen`, `other_network_needs_proof`, `many_tabs_draw_unnoticed`, `parallel_hands_are_listed` |
| 3 | Ten people work without network all day | *Reviewer*, 12 hours (R-82). Remains: a changed client, whose work still arrives only as a separate version, and is counted (§3.4) | `offline_limit_keeps_work`, `work_after_takeover_is_separate` |
| 4 | No wall inside a company | *Reviewer.* `holder_id`; policies that read seat, role and payment themselves; content only through functions; equal files only inside a drawing; log without names of drawings for administrators (§4.1, §4.2) | `wall_inside_company` (every person of §4.3 against every table, raw SQL), `equal_files_say_nothing`, `role_change_closes_pen` |
| 5 | An administrator reaches drawings by a detour | *Reviewer.* Drawings never follow a seat, invitations die with their author, only the owner touches the owner's seat (§6) | `returned_seat_brings_no_drawings`, `invites_die_with_inviter`, `admin_cannot_unseat_owner` |
| 6 | The hand-over gives away too much, or to the wrong one | *Other.* No copy "without history": one number per drawing hides the past from the receiver, for any number of drawings at once. Only the owner, with password or a signed click, seat locked, reversible, with a notice (§6). An upload begun before it goes to the owner alone (§3.3) | `receiver_sees_no_past` (also not in the files underneath), `handover_needs_owner_and_proof`, `handover_races_leaving`, `late_upload_after_handover_is_the_owners` |
| 7 | Saved records are orders from somebody else | *Other*, and better: records hold results, so nothing in them is executed. What remains is hostile content: the same checks as for a file, in a worker of its own (§3.1, §3.7) | `crafted_record_reaches_nothing`, `broken_record_opens_last_good`, `record_is_checked_like_a_file` (with records changed at random), `every_released_format_opens` |
| 8 | A slow upload outlives the session | *Other.* Not a check repeated in every route but no other way to write: three functions of the database, judged at the end. No seconds after recovery and misuse. `FOR SHARE` runs inside the functions, so the server's role needs no right on the pen at all (§3.3, §2.3) | `slow_snapshot_after_leaving` for every writing route, `pen_after_end_is_refused`, `recovery_gives_no_seconds`, `app_role_cannot_write_content` |
| 9 | Handing over a session can lose work | *Other.* A `snapshot` record enters only with its version, so the log is always whole; an upload begun within the 5 seconds may end as a separate version. No announcement of its own (§3.2, §3.3) | `takeover_during_snapshot_record`, on a slow line |
| 10 | Recovery leaves doors open | *Reviewer.* `epoch` in everything that is pending. Added: an old undo link kills the younger ones (§1) | `recovery_voids_everything_pending`, `oldest_undo_link_wins` |
| 11 | A stolen password opens everything | *Other*, because of R-83: no mail at login. Stolen passwords refused, notice, *It was not me* against younger browsers, a new browser is slow with much and cannot take over the account (§1). **Accepted:** a thief with the password reads up to 30 drawings at once and one a minute after that, until the owner reacts. **If nobody reacts for 24 hours, the thief's browser becomes a usual one** and may do what the owner may. So the mail about the new browser is the real wall here. Changing the password takes the standing of a usual browser from every one but the present, and *Forgot password* does the same without the old password | `stolen_password_list`, `not_me_puts_younger_browser_out`, `young_browser_cannot_say_not_me`, `new_browser_cannot_take_over`, `new_browser_bulk_is_slow` |
| 12 | Five stolen minutes become a month | *Reviewer.* A signature over the very request for single clicks, the password for the rest (§2.1, §4.4) | `pass_alone_cannot_allow_or_buy` |
| 13 | The question for the AI misses the redirect host; stolen double click; small windows | *Reviewer* (§5.1, §5.2). The question page alone gets an open opener policy, the login keeps the strict one | `redirect_host_is_shown`, `early_click_does_nothing`, `client_id_is_its_address`, `popup_sign_in_comes_back`, `login_cuts_opener` |
| 14 | "You can undo every step" is not true | *Reviewer.* `undo` family refused, one `before_ai` for each drawing and activation, and the first change waits for it; the text promises the version (§5.6, §5.7) | `ai_cannot_touch_undo`, `each_drawing_has_before_ai`, `first_change_waits_for_before_ai`, `before_ai_survives_full_undo` |
| 15 | Payments: four gaps | *Reviewer.* Orders, a number before asking, net amounts, `disputed` (§7, §8.2) | `second_checkout_pays_only_itself`, `slow_state_does_not_win`, `tax_is_not_a_difference`, `dispute_ends_subscription` |
| 16 | One stranger or customer can stop everybody | *Reviewer* for the login. Disk: *other*, because the owner wants no wall for saving: we are told, and only who pays can store. The conversion is gone from the server (R-90), and BidCad has a fixed share of the machine (§1, §3.6, §8.6) | `known_browser_logs_in_under_attack`, `server_has_no_engine`, `share_reached_loses_nothing` |
| 17 | Sealed journal: nonces, moved entries | *Reviewer.* A key per journal, random nonces, place authenticated, no import (§3.5) | `moved_entry_is_refused`, `other_account_reads_nothing` |
| 18 | One relay for many people | **Accepted.** "Never the drawing itself" was wrong and is corrected (§9.1). No limit per hour or day (R-87) | `endless_ai_loop_slows_nobody`, `many_calls_wait_and_all_answer` |
| 19 | The 30 days are avoided by changing the mail | **Accepted**, shown to the owner in the log (§6). Can happen since the first version has the change of mail (§1) | `mail_change_of_member_is_shown` |
| 20 | One stranger or one customer still shuts everybody out: the lines of the login, the sockets and the open calls had no share per account | *Reviewer.* The kept place of the login is for members, an account stands once in a line; sockets and open calls are counted per account (§1, §5.5, §8.6), and BidCad has a limit of its own at the proxy (§8.4) | `one_free_account_does_not_block_login`, `silent_sockets_hold_nothing`, `thousands_of_open_calls_of_one_account` |
| 21 | One customer fills the database, and everything stops | *Reviewer.* Rows go into files after 4 MiB of a drawing or 8 MiB of an account too, not only at a mark; growth is watched, and the last 10 % are kept from whoever filled the rest (§3.6) | `records_without_mark_leave_the_database`, `one_account_cannot_stop_saving_of_others` |
| 22 | "Saved" is said, and rows are removed, before the file is on the disk | *Reviewer.* Files are forced to the disk before anything counts, and a block is read again before its rows go (§3.6) | `power_cut_after_each_step` (upload, mark, block, removal) |
| 23 | Paying twice, and paying too little | *Reviewer.* An order knows its period and its end, is closed at the provider before it is replaced; one renewal per period, made by us; a payment too many goes back (§7, §8.2). Added: the open renewal follows the number of seats | `cancelled_order_paid_in_old_tab`, `old_subscription_charges_after_new_one`, `order_does_not_outlive_its_period`, `renewal_follows_the_seats`, `late_payment_of_expired_order_is_applied_or_given_back`, `charge_after_stopping_goes_back` |
| 24 | A finished film is lost at the logout, or lies open on a shared computer | *Reviewer.* Finished files are sealed, outlive the session and leave room for the journal (§3.5) | `finished_film_survives_logout`, `next_person_reads_no_finished_file`, `films_leave_room_for_the_journal` |
| 25 | "A new browser is slow with much" is avoided by deleting the cookies | *Reviewer.* Counted for the account over all its new browsers (§1) | `second_new_browser_gets_no_new_thirty` |
| 26 | Renders of an AI keep an account open for ever | *Reviewer.* A job counts only if it began within 12 hours after the person's last touch; one under way at the end finishes and its file is kept (§2.4, §2.3) | `ai_renders_do_not_keep_the_account_open`, `job_under_way_at_the_end_finishes`, `second_smaller_job_counts` |

Not followed, with the source: the first review calls the default check of `Origin` in `rmcp` unconfirmed; the statement was taken out and the check is switched on and tested. Everything both say about the code was found as described (Context).

### 10. Build order

**How several agents build side by side.** Each piece owns its files, with the isolation file of its area, and touches no others. A1 creates one empty module, route file, isolation file and range of migration numbers per area, all tables of §8.1 and all operations in `permissions.json`, and A2 all messages of `/ws/place`, so nobody has to open a shared file later. Some files belong to nobody, and the orchestrator puts them together at each merge: the lock files, `.sqlx`, `openapi.json` with its TypeScript types, the catalogues of translations, and the `index` files that only list modules. Whoever needs a change in the file of somebody else asks for it in the report. Each piece is reviewed before one that needs it starts. Tests of §9.5 belong to the piece that builds the defence.

**Can start at once, all side by side**

| Piece (task) | Owns | Done when |
|---|---|---|
| **A1. Frame and database** (P15.2) | The empty crates, workspace manifest, `server-core/{migrations, permissions.json, prices.json, history.json}`, `server-core/tests/sql/**`, `scripts/test-db.sh` | First the frame is handed in, then the rest: every table and column of §8.1 (those of 20 to 26 too), policies, `may`, `end_session` and what closes a pen; `wall_inside_company` in raw SQL; the five lines of §4.4 equal in file and SQL |
| **A2. Server base** (P15.2, first part of P15.22; from the frame of A1 on) | `apps/server/src/{main,config}.rs`, `middleware/**`, `server-core/src/{db,tenant,permissions,once,problem,clock,ids}`, `crates/web-protocol`, the generated part of `packages/api-client`, the frame of `tests/isolation`, layer rule, gate stage | A route without a row fails the gate; both walls hold one at a time; two equal requests at once act once; the server refuses wrong roles, rights and values at start; finding 16 (`server_has_no_engine`): **no crate of the engine in the server** |
| **B. Records and versions** (P15.5a, under way) | `crates/doc/src/{change,digest}*`, `crates/engine/src/{record,undoctl}*`, the files in `cmd/` that need it, the shared checks of the reader in `crates/io` | §3.1 for every command; one check refuses hostile records and drawings, and every drawing a file gives passes it; records changed at random in the gate; sample files of format 1 in the gate; one call of an AI is one step, also inside a group of the person |
| **C. Data file of tools and commands** (P15.9a) | `crates/mcp/web-tools.json`, `crates/mcp/src/web.rs` | Every command classified for the AI and for `look`; the test fails for a new one |
| **Measuring the history** (P15.23a, under way; its last figures with the records of B) | its own scripts, `docs/performance.md` | Every "to be measured" of §3.6 has its figure; A1 gets all values for `history.json`; the 10 GB of the database are confirmed or corrected |
| **Hosting on paper** (P15.19, first part) | `docs/adr/0011-*.md` | The seven points of §8.4, alarms, mail, the second address, and the test system of S10 are decided |

**After A1 and A2, all side by side.** Until G is ready they use a fixed test session. O needs no server and starts as soon as B and C are in.

| Piece (task) | Needs | Owns | Done when |
|---|---|---|---|
| **D. Accounts and mail** (P15.3) | A | `server-core/src/{accounts,mail}`, `routes/auth*.rs` | Findings 10, 11, 20 (login), 25 (which browser is new); change of mail with its undo link (19); the mails that never wait, a limit of mails for each account and day, and the end of a recovery link counted from sending; the mark "choose a new password" with the option of the emergency command (§1); mail by SMTP through the free service, which this piece chooses (ADR-0011 §6) |
| **E. Drawings, pen, records, uploads, history on the server** (P15.5b) | A, format of B | `server-core/src/{drawings,blobs,history}`, `*_saving_rules.sql`, `routes/drawings*.rs` | Findings 2, 8, 9, 21, 22, 25 (counted at every opening); each of the last 1,000 steps and every mark comes back, compared by digest; prepared files are refused; nothing is removed before its successor is checked and on the disk |
| **F. Journal per account and drawing, sealed; finished files; uploader** (P15.5c) | B | `engine-client/src/{journal,finished}*.ts`, `api-client/src/upload*.ts`, `workbench/src/engine/recovery.ts` | Findings 3, 17, 24; full storage is reported; versions packed and small pictures made in the browser, away from the drawing; recovery after a crash from the same journal |
| **O. Opening safely** (P15.5d) | B, C | `engine-client/src/opening*.ts`, `crates/wasm` (rights in the host of the engine) | Finding 7, with B; the engine refuses what the right does not allow, by menu, line, script and AI; with `look` alone it makes a DXF and nothing else |
| **L. Subscriptions** (P15.11, second part of P15.22) | A; `FakeProvider`, no provider chosen yet | `server-core/src/memberships` (this piece renames it to `subscriptions`), `routes/payments.rs` | Findings 15, 23 and every row of "Paying, walked through"; the three prices and the example of §7 to the cent; `read_only` looks and downloads, nothing more; *Pay now*, a seat given up, who keeps one of fewer seats; new terms (§7); this piece chooses the provider, which must cost nothing fixed (R-97) |

**Then, step by step**

| Step | Piece (task) | Needs | Owns | Done when |
|---|---|---|---|---|
| 3 | **G. One place** (P15.4) | D, E, F | `server-core/src/places`, `routes/place.rs`, `apps/server/src/ws.rs`, `api-client/src/place.ts` | Findings 1, 2, 12, 20 (sockets), 26; two confirms at once; 12 hours; three browsers |
| 3 | **H. Pages**, also for company, history and subscription (P15.7) | D, E, F | `workbench/src/account/**`, `apps/web` routing, `routes/assets.rs`, the three folders of the program | The texts of §2.2, §5.1 and §6 word for word; no name of a role in the interface; whole path by keyboard, small screens, in English (R-43), every text from the catalogue; "Saved" only after the answer of the server |
| 3 | **I. Companies** (P15.10) | D, E | `server-core/src/companies`, `*_company_rules.sql`, `routes/company*.rs` | Findings 4, 5, 6; leaving in one transaction, also by oneself; closing the company (§6.1); 30 days, kept by a guard too; after paying stopped only what §6 says |
| 3 | **Test system** (P15.19, second part) | A2 | `docker/`, its settings | S10. K, M and P and the review of §9.4 need it |
| 4 | **J. Handing over** (P15.6) | F, G | `e2e/specs/handover*.ts`, fixes in F and G | Network cut, hard kill, sleep, take-over in the middle of a command and of an upload: every confirmed command is found again |
| 4 | **K. Connector** (P15.8) | C, G, H, test system | `server-core/src/connect`, `apps/server/src/{mcp,oauth}.rs`, `workbench/src/ai/**` | Findings 13, 20 (calls); official conformance tests for both generations; the current versions of the common AI clients connect, **and it is written down which of them would still need registration**; somebody who is not technical connects their AI with the four steps and no help |
| 4 | **Q. My data, deleting, our own help** (P15.20b) | D, E, I, L | `*_deleting_rules.sql` (area 0800), `server-core/src/deleting`, `routes/account.rs` for *My data* and *Delete* | §6.1 with its tests; the times of the privacy text (N9); a line in the log for each drawing we open (N11), seen by whom it concerns |
| 5 | **M. Calls in the tab** (P15.9b) | K, O | `engine-client/src/ai.ts` | Findings 14, 18, 26 (jobs of an AI); one call is one undo step; frozen tab gives a clear answer |
| 5 | **N. Load** (P15.13, P15.23b) | E, K | `scripts/load`, `docs/performance.md` | 100 people and AIs at once inside the share of §8.6: no lost record; bytes per person known; the rows of 1,000 people fit the database; an AI at the highest speed for hours, whose marks stay for good; a render that outlives a take-over; endless loops slow nobody |
| 5 | **P. Final pass over the isolation** (P15.12) | all | `apps/server/tests/isolation` | Every defence of §9.5 taken out once, and its test seen to fail |

**To be done while building** (the 20 smaller points of the second review; each is part of "done" for its piece):

| | Piece | What |
|---|---|---|
| S1 | E | What our jobs remove for good (steps, versions, the bin) is first marked, and the bytes go 30 days later: without a copy a mistake in that job cannot be undone |
| S2 | E, O | After "the last changes could not be opened": first a whole version on top, then new records; `append` refuses a record whose `before` is not the last `after` (§3.7) |
| S3 | G | The new place may draw only when it has the pen, 5 s at most; otherwise the last batch of the old place would turn the *new* work into a separate version |
| S4 | E | An upload begun before a hand-over ends as a separate version for the owner of the company only (§3.3) |
| S5 | G | For the first 2 minutes after a restart every live session counts as present, so that a login still asks (R-67) |
| S6 | D | Recovery also voids the open invitations of that account |
| S7 | D, G | *It was not me* at a place that is closed already is proven by a signature with the key of the ended session, kept for this alone. The cookie `known` is not enough |
| S8 | Hosting | The proxy throws away an address header sent by the visitor (§8.4); a test sends one |
| S9 | Hosting | The switch for an attack has a second address, the old one stops answering for BidCad, and this is rehearsed (§8.4) |
| S10 | Hosting (P15.19) | A test system with invented drawings, reachable from the internet, with a database of its own and sign-up closed, away from the other products. The fixed test session must not exist in anything that is delivered: a test of the image |
| S11 | E | The daily list also names accounts with many separate versions, not only parallel pens |
| S12 | E | No sum over the blocks of a packed file: it is always larger than the true size and would refuse honest versions. Taken out of §3.6; both readers stop at the named size |
| S13 | E | A mark counts only if its digest is the one of the record of that step (one comparison in SQL) |
| S14 | A2 | The server refuses to start with values out of range (§0) |
| S15 | E | Uploads take turns by account and need a minimum speed; otherwise eight slow customers hold all 32 places |
| S16 | L | The first purchase needs neither password nor usual browser (§4.4): who signs up at the desk and confirms on the telephone must be able to pay |
| S17 | L | `failed_at` is set by the first failure only; a new try of the provider does not start the 7 days again |
| S18 | E, D | Many drawings put in the bin at once: a line and a mail to the person, and to the owner of the company |
| S19 | D | Wrong tries for unknown addresses are counted too; otherwise "Too many tries" tells which address has an account |
| S20 | P15.19b, later | Versions that move outside are encrypted too, and the computer of the monthly restore is wiped (§8.7) |

### 11. What the first version leaves out

The design as a whole is at the limit of what a small team can build **safely**. The following can wait without breaking a rule of the owner. The tables have room for all of it.

| Left out | What it costs |
|---|---|
| **Registration of older AI programs** | Those that know only the old way cannot connect. K writes down which. If a common one is among them, R-72 brings it back before the opening |
| **Passing the whole company to another owner** | Done by us, on request and with a check |
| **Starting without network** | Sealed work waits until the next login with network |
| **Trusted Types** (the browser itself refuses to make markup of plain text) | The policy, and the test with markup in every name, hold that alone for now. Every library of the page has to be looked at first |
| **Joining work of two places** (co-editing) | Separate versions that the person compares |
| Public links, a second process, keys in hardware, authenticator app and passkeys | As decided above; nobody misses them on the first day |

If more has to go, **administrators** are next. No rule asks for them, a third of the tests of §4.3 and most of finding 5 exist only because of them, and the price is that the owner of a company invites and says goodbye to everybody themselves.

**Opening in two steps** lowers the risk without leaving anything out: first single persons, whose drawings have only one wall that can fail, the one between customers; companies as soon as the review of the inner wall (§9.4) is done.

## Alternatives considered

| Question | Rejected | Why |
|---|---|---|
| §1 Identity | An external identity provider | R-66 wants the accounts in BidCad, and "one place with a confirmation" would still have to be built. |
| §1 Password | 8 characters with symbols and digits | People choose predictable patterns; NIST forbids composition rules and asks for 15 without a second factor. |
| §1 Guessing | Lock the account after failures | A stranger could lock any customer out. |
| §1 New browser | A button in a mail before the login goes on | It would close finding 11 better. R-83 excludes it, and mail does not count as a second factor. |
| §1 New browser | A list of stolen passwords of our own | Many gigabytes on a disk that is short. |
| §2 Binding | Tie a session to exactly one network address | Networks with several ways out would end honest work all day. |
| §2 Binding | Compare browser fingerprints | They change with updates and are easy to copy. |
| §2 Binding | Device Bound Session Credentials alone | Missing in two of the big browser families and on Linux. Good as an addition later. |
| §2 Binding | Sign every request | A signature for each batch and picture, and it stops nothing more: who can sign once can sign always. |
| §2 Take-over | Newest login wins without asking | R-67. |
| §2 Take-over | Refuse the new login until the old place logs out | A switched-off computer would lock its owner out. |
| §3 Pen | One pen per drawing, any number per session | Ten people behind one session could write ten drawings, and an owner could never work in a drawing that lies open in a member's background tab. |
| §3 Saving | Whole versions only | Seconds of work and megabytes for each pause on a large drawing. |
| §3 Saving | Send the commands and run them again when somebody opens the drawing | The first plan of this record. Smaller, but it executes what somebody else wrote down, depends on clipboard, files, options and the build of the engine, needs every old build for ever, and 199 calls of an AI could take longer to repeat than anybody waits. |
| §3 Versions | DXF as the stored form | It does not give back exactly the same drawing, so nothing could be compared. It stays the form of a download. |
| §3 Saving | The hub of ADR-0004 now | An engine per open drawing on the server: against R-90, and no need while one person writes. |
| §3 History | Every version whole | Simple, but many times the disk and the upload. |
| §3 History | Each version as a difference to the one before | Smaller, but the thousandth would need a thousand files. |
| §3 History | One version per hour or day | An AI makes 1,000 steps in a short time, and all but one state would be lost. |
| §3 History | The server packs, at night | The customer's computer does the work (R-90), and the whole version would have to be sent each time. |
| §3 Room | A quota per seat, new files refused at 80 % of the disk | Whoever draws must never meet it. Room is our concern; only in the last 10 % does the one account wait that filled the rest (§3.6). |
| §2 Activity | Count every job of an AI as activity | One render after the other would keep an account open for ever, on a computer where nobody sits. |
| §2 Take-over | Stop a render under way | Hours of work lost for nothing (R-68). |
| §3 Late work | Merge it into the newer drawing | Without the hub nobody can judge the conflict. A separate version loses nothing. |
| §3 Opening | Read versions and records directly in the working engine | A crafted one could take the other open drawings down with it. |
| §4 Separation | One schema or one database per customer | Migrations and connections grow with every person. |
| §4 Separation | Checks in the server only | One forgotten condition shows foreign drawings. |
| §4 Separation | The server sets the role for the database | Then a mistake in the server is a mistake in both walls. |
| §4 Ids | UUID version 7 | Shows when something was made. |
| §5 Execution | An engine on the server for the AI | Against R-90; the person would not see it, and native engine code can reach the disk. |
| §5 Speed | A limit per minute, hour or day | R-87. One call after the other is limit enough by nature. |
| §5 Sign-in | A fixed key to copy | It is passed on, never expires and does not end with the session. |
| §5 Sign-in | Codes to type on another device | A stranger can ask a customer to type one. |
| §5 Permission | New sign-in in each session | One more trip through the AI client each day; the click of §5.3 gives the same protection. |
| §5 Sign-in | A library or program of our own | §5.8: nothing to install (R-62), and AI programs on the web cannot reach it. |
| §5 Tools | All tools with a list of forbidden ones | A new command would be open by default. |
| §6 Leaving | Drawings follow the seat | Whoever controls the seat would control the drawings (finding 5). |
| §6 Mails | One account for private use and another for the company | Two logins, two places, and people would use one mail anyway. |
| §7 Payment | Build charging, invoices and taxes ourselves | Large, regulated, and different in each country. |
| §8 Doubles | A guard in each route | The one that was forgotten charges twice. |
| §8 DWG | Conversion on the server | R-90, and the only foreign file format that would be read there. |

## Consequences

**What stops being true in earlier documents.** The accepted records are not rewritten; this one decides.

| Document | No longer true | Still true |
|---|---|---|
| ADR-0002 | Sign-in by redirects to somebody else; one opener policy for every page (§5.2) | Worker, `committed`, isolation headers for the app |
| ADR-0004 | "An op is the committed record", which is run again: a record holds the result (§3.1). In this version there is no hub: the server orders, it does not execute. Its hub on the server is against R-90; a later one needs another home for the engine | Log, whole versions, digest, table shape |
| ADR-0005 | One journal per tab; "saving to a file or to the server is the system of record": now the log on the server is, continuously; child processes on the server for conversions; recovery by replaying commands | Recovery after a crash from the local journal, now with the records of §3.1 |
| ADR-0006 | `SameSite=Lax`; `/mcp` protected by a local token | One origin, ports, local services |
| `plan.md` §1 (first criterion), §3.2, §5.6 (points 3 and 4), §5.7, §5.8, §5.9, §11, phases 7, 8.4 and 13 | No accounts, identity from a host, "no cookies of its own", random ids of version 7, equal files shared between customers, `/convert` and `/plot` on the server, an engine in request handlers, recovery by replaying commands | Storage interface, embedding as a component |
| `packages/workbench/src/host` | "BidCad has no accounts of its own" | The bridge for embedding and for development |
| `crates/mcp`, `scripts/control.py` | Being the model for the web connector | Tools for development on this computer. `control.py` uses port 47320, which belongs to the server, and must move |
| Service worker (`apps/web/vite/pwa.ts`) | Keeps every file of the program | Must keep `app` and `use` only while the right lasts (§4.2) |

The skill `axum-backend` was corrected together with this record.

**Good**

- The hard promises (one place, no late write, both walls, one connection, nothing twice) are rules of the database. A check forgotten in a route does not break them.
- The server stays small: it stores, orders and relays. It has no engine, so nothing heavy can move there by accident.
- One mechanism for every end of a session, for every action that must not happen twice, one file for all rights and one for everything an AI may do.
- Opening a drawing runs nothing that somebody wrote down, and needs no old build of the engine.
- No running costs except the machine that exists and the provider's share of each payment.

**The price**

- An AI needs an open, awake tab. On a telephone or in a tab hidden for long it will often get "not answering".
- Taking turns with one account cannot be prevented, only two at a time. A program that signs for others is found the next day, not at once.
- Without a second factor, whoever knows the password gets in until the owner reacts.
- Whoever leaves the computer for 12 hours logs in again.
- Part of the logic lives in functions of the database. They need tests in SQL and people who can read them.
- **Without a copy outside, a dead disk is the end of all drawings and accounts** (R-95, §8.7).
- Every format of records and versions that was ever released must stay readable: a reader, sample files and the formula of its digest for each.
- What is stored is a form of our own. Only BidCad turns it into a DXF.
- Before the last 1,000 steps only every 200th state can be brought back, not every single change.
- Room is not limited, so somebody of us has to read the daily list and answer the alarm of fast growth.
- We operate our own sign-in for AI clients. It is small and follows the standard, and it needs the reviews of P15.8 and P15.16.
- The free mail service has a limit for each day. What is above it waits until the next day, recovery and confirmation first (ADR-0011 §6).
- One shared machine: when it is down, people can go on drawing in an open tab, but not log in.

## Verification

- Every row of §9.2 (the dead disk excepted) and §9.5 and every gap of §5.8 has a named test, and P15.12 and P15.16 check that each exists and fails when its defence is taken out.
- The isolation table (§4.3) runs in the gate for every route, message and tool; the three tests of §4.4 for every right.
- §2: ten parallel confirms, a confirm against a logout, lost and late answers of the proof, a power cut after each step, the clock moved past each limit. Run against a real database, repeated with random timing.
- §3: the record of every command applied in a fresh engine; sample files of every released format; random cuts of the network and hard kills while a scripted person draws. The test counts confirmed commands, and all must be in the drawing, in the log or in a separate version. Afterwards each of the last 1,000 steps and every mark of a drawing with 10,000 steps is brought back and compared, and none of them needs more than three files for its version.
- §5: conformance tests of both protocol generations, the hostile drawing, a hidden tab in three browsers, and an endless loop next to people who draw.
- §8.2: each row of "Paying, walked through" with a provider that repeats, delays, swaps and swallows messages.
- §2.4, §3.5: a render of 13 hours, one that hangs, one that is taken over, one after the other started by an AI, and the finished files of each after the next login, with a clock that is moved.
- §8.5, §8.6: `server_has_no_engine`; 100 people at once inside the share; each ceiling reached on purpose by one account, with nothing lost and all others served; the power cut after each step of saving.

## References

Looked up on 2026-12-24.

- MCP 2026-07-28: [changes](https://modelcontextprotocol.io/specification/2026-07-28/changelog), [authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization), [its security considerations](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/security-considerations), [client registration](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/client-registration), [Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http), [versions](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning), [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools), [deprecated features](https://modelcontextprotocol.io/specification/2026-07-28/deprecated), [security practices](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices)
- [`rmcp` and its supported revisions](https://github.com/modelcontextprotocol/rust-sdk)
- OAuth: [2.1 draft](https://datatracker.ietf.org/doc/draft-ietf-oauth-v2-1/), [RFC 9700 security practice, §4.14.2](https://www.rfc-editor.org/rfc/rfc9700#section-4.14.2), [RFC 9728 resource metadata](https://www.rfc-editor.org/rfc/rfc9728), [RFC 8414 server metadata](https://www.rfc-editor.org/rfc/rfc8414), [RFC 8707 resource indicators](https://www.rfc-editor.org/rfc/rfc8707), [RFC 9207 issuer](https://www.rfc-editor.org/rfc/rfc9207), [RFC 9449 tokens tied to a key](https://www.rfc-editor.org/rfc/rfc9449), [RFC 8252 loopback addresses, §7.3](https://www.rfc-editor.org/rfc/rfc8252#section-7.3), [client ID metadata documents](https://datatracker.ietf.org/doc/draft-ietf-oauth-client-id-metadata-document/)
- Sessions tied to a device: [W3C draft](https://w3c.github.io/webappsec-dbsc/), [support data](https://github.com/mdn/browser-compat-data/blob/main/http/headers/Secure-Session-Registration.json), [Mozilla's position](https://github.com/mozilla/standards-positions/issues/912), [WebKit](https://github.com/WebKit/standards-positions/issues/281)
- Browser: [WebCrypto, key storage](https://www.w3.org/TR/webcrypto-2/), [IndexedDB `durability`](https://developer.mozilla.org/en-US/docs/Web/API/IDBDatabase/transaction) and [its default](https://developer.chrome.com/blog/indexeddb-durability-mode-now-defaults-to-relaxed), [opener policy](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cross-Origin-Opener-Policy), [Fetch, `keepalive` limit](https://fetch.spec.whatwg.org/), [freezing of hidden tabs](https://developer.chrome.com/blog/freezing-on-energy-saver), [`CompressionStream` support](https://github.com/mdn/browser-compat-data/blob/main/api/CompressionStream.json)
- Passwords: [NIST SP 800-63B-4](https://pages.nist.gov/800-63-4/sp800-63b/authenticators/), [OWASP password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html), [OWASP authentication](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html), [RFC 9106 Argon2](https://www.rfc-editor.org/rfc/rfc9106), [list of stolen passwords: no key, no cost, five characters of the hash](https://haveibeenpwned.com/API/v3#PwnedPasswords)
- PostgreSQL 18: [row security](https://www.postgresql.org/docs/18/ddl-rowsecurity.html), [`security definer` functions](https://www.postgresql.org/docs/18/sql-createfunction.html), [locking and the right to update](https://www.postgresql.org/docs/18/sql-select.html), [waiting for a unique value](https://www.postgresql.org/docs/18/index-unique-checks.html), [what is looked at again after waiting](https://www.postgresql.org/docs/18/transaction-iso.html), [`NOTIFY` and its 8,000 bytes](https://www.postgresql.org/docs/18/sql-notify.html), [`set_config`](https://www.postgresql.org/docs/18/functions-admin.html), [continuous copies of the log, and what happens when they are stuck](https://www.postgresql.org/docs/18/continuous-archiving.html)
- Files and packing: [`object_store`, not used: its local storage does not force files to the disk unless asked](https://docs.rs/crate/object_store/0.14.3/source/src/local.rs), [zstd and the head of a frame, RFC 8878](https://www.rfc-editor.org/rfc/rfc8878.html), [an older state as reference (`refPrefix`)](https://github.com/facebook/zstd/blob/dev/lib/zstd.h)
- Keys against doubles: [draft of the IETF, version 09](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/) · [Licences of Redis](https://redis.io/legal/licenses/)
- Service in front: [body size by plan](https://developers.cloudflare.com/workers/platform/limits/), [timeouts](https://developers.cloudflare.com/fundamentals/reference/connection-limits/), [sockets](https://developers.cloudflare.com/network/websockets/), [what is kept](https://developers.cloudflare.com/cache/concepts/default-cache-behavior/), [address of the visitor](https://developers.cloudflare.com/fundamentals/reference/http-headers/), [protection by plan](https://developers.cloudflare.com/ddos-protection/), [terms](https://www.cloudflare.com/service-specific-terms-application-services/)
- Code: `packages/engine-client/src/{journal,client,instance}.ts`, `packages/workbench/src/engine/recovery.ts`, `crates/engine/src/{track,undoctl,vfs}.rs`, `crates/doc/src/array.rs`, `crates/engine/src/lisp/startup.rs`, `crates/engine/src/cmd/{edit,clipboard,lisp}.rs`, `crates/engine/tests/all/registry_walk.rs`, `crates/mcp/src/{tools,model,server,backend}.rs`, `crates/{mcp,protocol}/Cargo.toml`, `crates/film/src/write.rs`, `apps/web/vite.config.ts`, `scripts/control.py`
