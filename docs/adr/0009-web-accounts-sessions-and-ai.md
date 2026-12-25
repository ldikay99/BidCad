# ADR-0009: BidCad on the web: accounts, one place at a time, saving, AI connection, companies and memberships

- **Status:** Proposed (accepted after the security review asked for in P15.1)
- **Date:** 2026-12-24
- **Related:** [REGLAS.md](../../REGLAS.md) R-61 to R-72 (R-33 and D-14 are superseded) · [plan.md](../../plan.md) phase 15, §5.6, §5.7 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) · [ADR-0004](0004-collaboration-model.md) · [ADR-0005](0005-crash-containment.md) · [ADR-0006](0006-local-runtime-and-ports.md)

Words used here with one meaning only:

| Word | Meaning |
|---|---|
| **Account** | One person, one mail address, one password. |
| **Place** | The browser profile in which an account is logged in. All its tabs are the same place. |
| **Session** | The server's record that an account is logged in at a place. At most one is live per account. |
| **Workspace** | What owns drawings: a person or a company. In the database: `tenant`. |
| **Seat** | What a company buys and gives to one person (the rules call it a "place" of the company). |
| **Lease** | The right of one tab to write one drawing. |
| **AI client** | The program of the person that speaks MCP. BidCad ships none. |

## Context

- BidCad will be hosted and paid per person (R-62). One account works at one place only (R-63), logging in elsewhere asks first (R-67), nothing is lost when a place is closed (R-68), nobody reaches what belongs to another (R-64), an AI works only through the open session (R-69), a company keeps its drawings (R-70), the prices are fixed (R-71), and connecting an AI must be clear to somebody who is not technical (R-72). No codes by mail or telephone for now (R-67). No AI inside the product (R-61).
- **There is no server yet.** `apps/server`, `crates/server-core` and `packages/api-client` do not exist. What exists and is reused:
  - The engine runs in the browser, one `Session` per tab, with no access to files of the computer (ADR-0002, `crates/engine/src/vfs.rs`). In a native build the same functions fall back to the real disk, so an engine on the server must never run commands sent by a client.
  - The recovery journal (`packages/engine-client/src/journal.ts`): committed command records plus a snapshot after 50 commands or 120 s.
  - An MCP server (`crates/mcp`) with 25 tools (3 more with a window), protocol revision 2025-06-18, made for one trusted person on their own computer.
- **The journal cannot be uploaded as it is.** Read in the code on 2026-12-24:
  - It belongs to a tab (`bidcad-journal:page:/…`), not to an account or a drawing. On a shared computer the next person is offered the drawing of the one before.
  - A record (`Committed`, `crates/engine/src/track.rs`) does not say which drawing it changed.
  - Pasting does not carry the clipboard, and copying makes no record, so a paste that follows a snapshot cannot be replayed in a fresh engine. The options a command remembers (`LastUsed`) are not in the snapshot either.
  - UNDO asks for a full snapshot each time. On a large drawing a snapshot takes seconds ([performance.md](../performance.md)).
  - Write errors (storage full) are ignored, and nobody is told.
  - The state digest, the operation context and the handle ranges of ADR-0004 are not built.
- Facts about the outside, looked up on 2026-12-24 (links under References):
  - **MCP, revision 2026-07-28**, is the newest. It has no handshake and no protocol session; every request stands alone. Servers must check `Origin` and answer 403. Dynamic client registration is deprecated in favour of **client ID metadata documents**. Authorization is OAuth 2.1 with protected resource metadata (RFC 9728), resource indicators (RFC 8707) and PKCE. It does not require tokens tied to a key of the client (RFC 9449), so we cannot count on them.
  - `rmcp` 3.17.0 implements 2026-07-28 and stays compatible with 2025-11-25 and older. It checks `Host`; its check of `Origin` is off by default.
  - **Device Bound Session Credentials** exist only in browsers built on Chromium, on Windows and macOS, and fall back silently without a hardware key. Mozilla's position is negative; Safari gives no signal.
  - **WebCrypto** keys marked non-extractable cannot be read by scripts. The specification promises nothing about how the browser stores them on disk.
  - Browsers may freeze a hidden tab that uses much processor time (after five minutes hidden, in energy saver). They slow down its timers sooner.
  - PostgreSQL: superusers and roles with `BYPASSRLS` ignore row security, table owners too unless it is forced, and foreign key checks always ignore it.
  - Guidance for passwords without a second factor: at least 15 characters, no composition rules, no forced renewal, a list of forbidden common passwords (NIST SP 800-63B-4).

## Decision

### 1. Accounts

**Password.** 15 to 128 characters, spaces and any script allowed, normalised to NFC. No composition rules and no renewal. Refused: entries of a local list of common passwords (its origin cleared under ADR-0003) and the person's own mail or name. The page shows how to build one from several words. Reason: without codes, the password is the only lock, and length is what holds against guessing.

**Hash.** Argon2id, 64 MiB, 3 passes, 1 lane, 16-byte salt, 32-byte output, stored as a PHC string. It is made again at login when the parameters have changed. At most 2 run at once, the rest wait; beyond 32 waiting the answer is 503. Reason: above the OWASP minimum (19 MiB, 2 passes) with a fixed ceiling of 128 MiB for the server.

**Mail confirmation.** No session exists before the address is confirmed. Every link sent by mail follows one rule:

- 256 random bits, only the SHA-256 is stored, used once.
- It is carried behind `#`, so it reaches no server log and no referrer.
- It opens a page with a button. Only the button uses it, so a mail scanner that opens links does no harm.
- Lifetimes: confirmation 24 h, recovery 30 min, going on with a login 30 min, undo of a mail change 7 days.

**Same answer for all.** Signing up with a known address, recovering an unknown one and logging in with either wrong value give the same body, and the same work is done (a hash against a dummy). The mail says what happened, the screen does not.

**Recovery** sets a new password, ends the live session and revokes the AI connection. It then goes through the normal login; it does not log in by itself.

**Change of password** asks for the current one, keeps the present session, revokes the AI connection, forgets all known browsers and sends a notice.

**Change of mail** asks for the password. The new address counts after it is confirmed. The old address gets a notice with a link that brings it back, ends every session and starts recovery.

**Guessing.** Failures are counted, accounts are never locked:

| Counter | Budget |
|---|---|
| A browser that logged in to this account before (signed cookie `__Host-known`) | 10 failures, counted for this browser alone |
| All unknown browsers together, per account | 10 an hour, 50 a day |
| Per network (IPv4 address, IPv6 /64) over all accounts | 50 failures an hour |

When a budget is used up, the server **stops checking passwords** for that counter and says "we sent a mail to go on". The link makes that browser a known one. At most one such mail an hour is sent per account. So a stranger who fails on purpose costs the owner nothing at their usual browser, and one mail at a new one.

**Notice.** A right password from an unknown browser sends a mail with browser, system, time and the way to recovery, whether or not the login is then completed.

**Mail** is written to `mail_outbox` in the same transaction as what caused it, and sent by a job with retries. A failing mail server never fails a request.

**Place for the second factor.** Login is a row that moves through stages: `password → factor → place → session`. Today `factor` is skipped. Later a table of factors and one stage are added; routes, sessions and screens stay.

### 2. One place at a time

**The guarantee is in the database**, not in the code of a route:

```sql
create unique index one_live_session on sessions (account_id) where ended_at is null;
```

#### 2.1 What ties a session to its browser

1. **Cookie** `__Host-session`: 256 random bits, `HttpOnly; Secure; SameSite=Strict; Path=/`. Only its hash is stored. `Strict` works because the server never renders by cookie: the page loads first and then calls the API itself, also after a link from a mail or an AI client.
2. **Key**: at login the page makes an ECDSA P-256 pair with WebCrypto, not extractable, kept in IndexedDB. The server stores the public half with the session.
3. **Proof**: the page signs `"bidcad-place-v1" | origin | session id | chain`. `chain` is a value from the server that nobody else can compute and that is used once. The server answers with the next `chain` and a **place pass**: an HMAC token with session, account and expiry (5 minutes). It lives only in memory.
4. **Every API call needs both** the cookie and the pass (header `X-Place-Pass`), and both must name the same live session. The socket sends the pass as its first message. The header also stops cross-site requests.

One tab at a time makes the proof (Web Lock `place-proof`), one minute before the pass ends, and gives pass and `chain` to the others through a `BroadcastChannel`.

**Rule of reuse** (for `chain` here and for refresh tokens in §5):

- Each value has exactly one successor, computed from it (HMAC with a secret of the server). Asking twice gives the same answer, so an answer lost on the network does no harm.
- An old value is accepted **only while its successor was never used**. A successor counts as used as soon as it, or the pass or access token that came with it, was used once. The page stores the next `chain` before it uses the pass.
- Anything older means two copies are in use: the session ends (for §5: the permission is revoked) and the person is told why.
- Refresh tokens have 30 s of tolerance after the first use of the successor, for AI clients that renew twice at the same moment. `chain` has none, because the Web Lock already orders the tabs.

What it achieves, stated honestly:

| Case | Result |
|---|---|
| Cookie copied (extension, log, backup) | Useless: no key, no pass. |
| Cookie and pass copied together (a bad browser extension) | Works until the pass ends, 5 minutes at most. |
| A foreign script running in our page | Cannot copy the cookie or the key, but acts as the person while the page is open. Defence is the content security policy (§9.2). |
| Whole browser profile copied and used **at the same time** | One of the two presents a used `chain` within one pass lifetime; both are out. |
| Whole profile copied and used **in turns** | Not prevented. The next proof of the original finds out and ends it. |
| Remote desktop, or people sitting down one after another | Not prevented and not detectable. It is still one place and one person at a time. |
| Malicious software on the computer | Not prevented by any web page. |

Hardware-bound sessions (DBSC) are not in the first version. The column `sessions.binding` leaves room, and they can be added for the browsers that have them without changing anything else.

#### 2.2 Logging in when the account is open elsewhere

1. `POST /auth/login` with mail, password and the new public key. If a session is live and present, the answer is `open_elsewhere` with **browser, system, since when and last seen**, plus a one-use ticket (5 minutes, tied to that public key). **No cookie is set.** Nobody without the right password learns any of this.
2. The other place receives `place.asked` and shows "Someone is logging in to your account from Firefox on Windows", with *It was not me*. It also sends its pending work at once. *It was not me* cancels the ticket, uses up the budget of unknown browsers (so the next attempt needs the mail) and opens the change of password.
3. **Cancel** deletes the ticket. Nothing else changed.
4. **Confirm** is one transaction:

```sql
select 1 from accounts where id = $account for update;      -- the second confirm waits here
-- the live session must still be the one the person was shown, else: 409 with what is open now
update sessions       set ended_at = now(), end_reason = 'taken_over' where id = $old;
update ai_connections set active_session = null where account_id = $account;
update drawing_leases set state = 'closing', closes_at = clock_timestamp() + interval '5 s'
                      where session_id = $old and state = 'open';
insert into sessions (...);
update login_tickets  set used_at = now() where id = $ticket;
insert into audit_log (...);
```

The person reads, without technical words:

> **Your account is open somewhere else**
> Firefox on Windows, since 9:12.
> You can only work in one place at a time. If you go on here, BidCad closes there. Everything is saved.
> **[Go on here]** [Cancel]

And at the place that was closed:

> **BidCad was closed here**
> Your account was opened in Firefox on Windows at 14:05. All your work is saved.
> **[Log in here again]** [It was not me]

If something could not be sent, the third sentence is instead: "Some of your last work is still on this computer. Log in here again to bring it back." Here *It was not me* starts recovery by mail.

The account page lists the places of the last 30 days. Many changes in one day are shown there and written to the log; they do not block anybody.

**Two confirms at the same moment:** the lock puts them in order. The second one finds another session than the one it was shown, gets 409 with the new state, and the person must confirm again. Nobody is thrown out by a click that meant someone else.

#### 2.3 What the closed place can still do

| From the commit on | |
|---|---|
| Read, open, list, AI, new leases | Refused at once: 401 `place_ended`. |
| Append work to a drawing it held | Accepted for **5 seconds**, then refused by the database itself (§3.3). For this one route the pass of the ended session is still accepted until then. |
| Screen | `place.ended` with browser, system and time. The drawing is taken off the screen; the page says who took over and that everything was saved, or what is still kept on this computer. |

A place that is not reachable learns it at its next contact. Until then its screen still shows the drawing, but it can write nothing.

Every way a session ends uses this one path: taken over, logged out, seat taken back, password recovered, misuse found, expired.

#### 2.4 When the computer was just switched off

- The server pings each socket every 20 s. The browser answers by itself, so a slowed-down tab still counts as present.
- A session is **present** while a socket answered, or a request came, within the last **2 minutes**.
- A login finding a session that is live but **not present** does not ask. It ends the old session in the same transaction and says "BidCad was still open in … until 14:05; work not sent there comes back when that computer connects".
- Without any login, a laptop that wakes up goes on where it was.
- Sessions expire after 12 h without use, or after 30 days when the person ticked "stay logged in on this computer". Both are configurable.

A private window, another profile or another browser is another place, as R-63 says.

### 3. No lost work

**Decision: the browser sends the committed records it already makes; the server stores them in order and never executes them.** Snapshots made by the browser shorten the replay. This is the storage half of ADR-0004 without its hub, so live co-editing can be added on the same tables.

#### 3.1 What must change in the engine first

1. A record names its drawing.
2. A record is **self-contained**. A paste carries the clipboard as DXF text up to 256 KiB; commands carry the remembered options they used. What cannot be made self-contained is marked `snapshot: true`.
3. Undo and redo are replayed like other records. Only an undo that goes back past the last snapshot asks for a new one.
4. A 64-bit digest of the drawing, cached per storage chunk, goes with each batch and is compared after a replay.
5. **Proof for every command:** the registry walk (`crates/engine/tests/all/registry_walk.rs`) runs the documented examples of all commands. For each one, the records are replayed in a fresh engine started from the snapshot before it, and the drawings must be equal. A command that fails must be marked `snapshot`, or the test fails.

#### 3.2 What is saved, when, and where

| Moment | What happens |
|---|---|
| Command committed | Written to the journal of this drawing in the browser, sealed (§3.5). Shown as "Saving". |
| At most 1 s later | Batch to `POST …/drawings/{id}/ops`. On success "Saved". |
| 5 s without input, if the last snapshot cost less than 5 % of the time since it was made | Snapshot in the background. A small drawing gets one at almost every pause, a large one seldom. |
| Closing a drawing, logging out, marked record, before the first change of an AI connection | Snapshot. |
| 200 records or 4 MiB since the last one | Snapshot at the next pause. |
| Page hidden or closed | The last small batch with `fetch` and `keepalive` (browsers allow 64 KiB). The rest is in the sealed journal. |
| Storage of the browser full or blocked | A visible warning, and batches are sent without waiting. Never silent. |

A snapshot is the same DXF the recovery uses today, compressed with gzip in the browser, uploaded straight through the server into object storage. A record above 256 KiB is replaced by a snapshot. No snapshot is made right after opening, because nothing has changed.

Files a drawing needs (references, pictures, fonts of the person) are saved with it once, as `drawing_files`.

A half-finished command is not a record. When a place is closed in the middle of one, the browser first ends it as Enter would if that step accepts Enter, and otherwise cancels it. What the person had confirmed stays.

#### 3.3 One writer, and nobody writes late

A tab that opens a drawing to edit gets a **lease** with a number, the *fence*, that only grows. Each append carries fence and expected head, and all is checked in one statement:

```sql
with holder as (
  select 1 from drawing_leases
   where tenant_id = $t and drawing_id = $d and fence = $fence and session_id = $s
     and (state = 'open' or (state = 'closing' and clock_timestamp() < closes_at))
   for share)
update drawings set head_seq = head_seq + $n
 where tenant_id = $t and id = $d and head_seq = $base and exists (select 1 from holder)
returning head_seq;
```

No row returned means nothing was written. The row lock puts the append and the confirm of §2.2 in order, so there is no gap between them.

- **A lease is granted by the role `bidcad_auth`**, after `open_drawing` allowed it, in a transaction that first locks the session row (`… where id = $s and ended_at is null for share`). Otherwise a request already on its way could get a lease for a session that ended a moment before.
- A new lease waits until the old one says `flushed`, or until its 5 seconds are over.
- The same batch sent twice (answer lost) is recognised by client id and client sequence and answered as before.
- A second tab of the same place opens the drawing for reading, with "Work here instead", which moves the lease after a flush.
- A colleague opens it for reading and sees who is working on it. The lease is free when it is closed or its holder is not present for 2 minutes.

#### 3.4 Work that comes back late

An open tab without network goes on drawing; everything stays in the sealed journal. When it connects again:

1. Same account logged in, and still with access to that drawing? If not, nothing is sent (§6 for former members).
2. Head on the server is the one this work started from: the tab takes a new lease if it lost its own, and the work is appended as if nothing had happened.
3. Head has moved: the browser replays its work on its own base and uploads the result as a **separate version**, "Work from Firefox on Linux, 24 December 14:05". It never touches the newer drawing. The person sees a notice with *Open* and *Use this one*; using it makes a new version on top and deletes nothing.

Starting BidCad without network is not in the first version. The sealed work waits.

#### 3.5 What stays on a shared computer

- All local data is kept per account and workspace: journals, recent list, file handles, own fonts, picture history. Today all of it is common to the browser.
- Journal entries are sealed with AES-GCM. The key comes from the server at login, one per account **and** workspace (derived from a secret of the server, not stored), imported as non-extractable.
- **Logging out** first sends everything, then deletes the data and the key of the account. If something could not be sent, the page says so and offers to wait or to download the drawing. If the person logs out anyway, only the sealed rest stays, readable again after the same account logs in here.
- When the place was closed from elsewhere the same happens as soon as the page learns it, or at its next start.
- The unsealed journal of today is offered once for import at the first login, then deleted.

This protects against the next person at the same browser. It does not protect against someone who copied the disk while the person was logged in.

#### 3.6 Versions and updates

- Automatic versions kept: one per 10 minutes of the last day, one an hour for 30 days, one a day after that. Named and separate versions stay until deleted.
- Deleted drawings stay in a bin for 30 days.
- When the storage quota is used up, **saving goes on**. New drawings and uploads are refused.
- Each record stores the build of the engine that made it. A new release tells open tabs, which make a snapshot at the next pause and then load the new build. A tail left by an older build is replayed with **that** build, which stays downloadable while such a tail exists.
- If the digest differs after a replay, the drawing opens at the last state that matched, the tail is kept, and the person and the log are told. Nothing is dropped in silence.

### 4. Strict separation

**Owner of everything is a workspace.** Signing up makes a personal one. A company is another. There is no drawing without `tenant_id`.

#### 4.1 Two walls

**Server.** The workspace is in the path: `/api/v1/w/{workspace}/…`. The browser may *name* it, and the server looks up on every request whether this account belongs to it. The result is an `Access` value (account, workspace, role, allowed to write). Only the type `TenantTx` hands out database connections for content, and it can only be made from an `Access`. Every function on a drawing takes a `DrawingRef`, which only `open_drawing(tx, id)` makes. Forgetting the check does not compile.

**Database.** Row-level security on every table with `tenant_id`:

```sql
alter table drawings enable row level security;
alter table drawings force  row level security;
create policy tenant_only on drawings for all to bidcad_app
  using      (tenant_id = nullif(current_setting('bidcad.tenant', true), '')::uuid)
  with check (tenant_id = nullif(current_setting('bidcad.tenant', true), '')::uuid);
```

`TenantTx::begin` runs `select set_config('bidcad.tenant', $1, true)` as its first statement. The value ends with the transaction, so a pooled connection never carries it on. Not set means empty, `nullif` makes it null, and no row matches. Foreign keys ignore row security, therefore they always contain the workspace: `foreign key (tenant_id, drawing_id) references drawings (tenant_id, id)`.

| Role | May | Pool |
|---|---|---|
| `bidcad_owner` | Owns the tables, runs migrations. Never used by the running server. | none |
| `bidcad_app` | Content tables, and reading the company tables, under row security. No access to accounts, sessions, tokens. | 15 |
| `bidcad_auth` | Accounts, sessions, AI connections, company tables. Of the content only `drawing_leases`, to grant and close them together with the session (§2.2, §3.3), and adding to `audit_log`. | 5 |
| `bidcad_backup` | Reads everything (`BYPASSRLS`), from the backup job only. | none |

Row security holds for `bidcad_auth` too. In tables with `tenant_id` it sees only rows of the workspace **or** of the account set for this transaction (`bidcad.tenant`, `bidcad.account`). The account is needed because one login touches the memberships and leases of one person in several workspaces. An invitation link names its workspace, so that it can be looked up the same way.

Neither of the two roles the server uses owns a table, is a superuser or has `BYPASSRLS`. The server checks this at start and refuses to run otherwise.

#### 4.2 Nothing to guess

- Public ids are random UUIDs (version 4). Version 7 would show when something was made. Order comes from `created_at`.
- "Not yours" and "does not exist" are the same 404: same body, same path through the code.
- Object keys are `t/<tenant>/<random>`. Equal files are stored once **only inside one workspace**. The server computes the hash itself and never answers "I have that already".
- Files are only served through the API, never by a public address of the storage.
- Drawings have no public links in the first version.

#### 4.3 A forgotten test fails the gate

1. Routes can only be registered through the OpenAPI router (`utoipa-axum`), so a route that is not in the document does not exist. `cargo xtask layers` refuses `.route(` elsewhere, and `sqlx::query` outside the storage modules of `server-core`.
2. `apps/server/tests/isolation/` (one file per area) holds one row per operation, per socket message and per MCP tool: how to call it with an id of somebody else.
3. The test `every_operation_has_a_case` compares that table with the OpenAPI document, the enum of socket messages and `web-tools.json`. **Missing row or leftover row: failure.** Operations without any id (login, health) must be listed with a reason.
4. Each row runs as: nobody, another person, a member of another company, a former member, a place that was closed, and the rightful owner. The owner must succeed, otherwise the row proves nothing. All others must get exactly what a random id gets.
5. The two walls are tested **one at a time**: the server with a database role that ignores row security, and the database with raw queries under the wrong workspace.
6. Another test reads the catalogue of PostgreSQL: every table with `tenant_id` has row security enabled and forced, a policy for each role that may touch it and none that is always true (except for the backup role, which needs none), and only composite foreign keys.
7. In the gate a missing test database is a failure, not a skipped test.

### 5. The AI connection

**The server only relays.** It checks who calls and passes the call to the tab in which the person has the drawing open. The engine there executes it, so the person sees it live, and the server needs neither engine nor graphics.

#### 5.1 What the person does and reads

**Four steps: copy an address, paste it in the AI, log in, allow.** The words "connector", "MCP", "token", "server", "authorize" and "client" appear on no screen. The menu entry is **Your AI**. `{AI}` is the name the program gives itself, `{domain}` where it comes from. These texts are the English source; the Spanish ones say the same.

**1. In BidCad, "Your AI"**

> **Use your own AI on this drawing**
> 1. Copy this address. `https://…/mcp` **[Copy]**
> 2. In the settings of your AI, add a new connection and paste the address.
> 3. Log in to BidCad if it asks you.
> 4. Choose **Allow**, and come back here.
>
> Keep BidCad open while your AI works. **[Show me how]**

**2. The AI opens a page of BidCad.** Logged in in this browser: the question of step 3 appears at once. Not logged in: the normal login with one line above it, "Log in to connect {AI}." If the account is open in another browser, the question of §2.2 comes first, as always.

**3. The question**

> **Allow {AI} to work on your drawing?**
>
> **It can** see the drawing you have open, and draw in it. You can undo every step.
> **It cannot** open your other drawings or the files of your computer, and it cannot delete or share a drawing.
>
> **What {AI} reads of your drawing is sent to the company of that AI.** What happens to it there is decided by your agreement with that company, not by BidCad.
>
> It works only while BidCad is open and you are logged in. You can end it at any time.
> Asked by: **{domain}**
>
> **[Allow]** [Do not allow]

One of these lines is added when it applies:

| When | Text |
|---|---|
| The answer goes to a program on this computer | "This is a program on your computer. Allow it only if you have just connected it yourself." |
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
| Logged in again, not confirmed yet | "**Go on with {AI}?** It can see this drawing and draw in it. What it reads is sent to the company of that AI. **[Go on]** [Not now] [Remove]" | "BidCad is waiting for you. Please go to BidCad and choose Go on. Then ask me again." |
| Nobody touched BidCad for 60 minutes | "**Are you still there?** {AI} is waiting for you. **[Go on]**" | The same as above |
| **Another AI asks to be connected** | "**{Old AI} is already connected.** Only one AI can work with your account at a time. If you allow {New AI}, {Old AI} is disconnected. **[Use {New AI}]** [Keep {Old AI}]", under the text of step 3 | – |
| The AI that was replaced asks again | Nothing | "Another AI is connected to this BidCad account now. Only one can work at a time. To use me again, connect me again in BidCad under Your AI." |
| No drawing open | Nothing | "No drawing is open in BidCad. Please open one. Then ask me again." |
| Another drawing in front | "{AI} works on *Plan A*. **[Work on this one instead]**" | "You are looking at another drawing in BidCad. Go back to Plan A, or choose Work on this one instead." |
| The person is in the middle of a command | Nothing | "You are in the middle of something in BidCad. Finish it, then ask me again." |
| Membership not paid | "Your AI can work again when the membership is paid." | "The BidCad membership is not paid. You can open and download your drawings, but I cannot work on them." |

What we cannot word: when a permission is gone for good, the AI's own program shows its own message and offers to connect again. For the 10 minutes after a replacement the old token therefore still gets the explanation above, and nothing else.

#### 5.2 Signing in

- `/mcp` is the resource. `/.well-known/oauth-protected-resource/mcp` and `/.well-known/oauth-authorization-server` describe it. BidCad is its own, minimal authorization server: authorize, token, revoke. One scope, `drawing`.
- Authorization code with PKCE S256 only. `resource` is required and must be the address of `/mcp`. The answer carries `iss`. Redirect addresses must match exactly; for loopback addresses only the port may differ (RFC 8252).
- **Clients** identify themselves by a client ID metadata document. The server fetches it over HTTPS from public addresses only (checked after resolving, and connected to that same address), without following redirects, 10 KiB and 5 s at most. Dynamic registration stays available behind a switch for older clients; an entry that is not used within an hour is deleted.
- **The question** of §5.1 is a page of BidCad and needs a live session and its place pass. No codes to type, because those are easy to obtain by fraud. `{domain}` is the host of the metadata document, or of the redirect address for a client that registered itself; it is always shown, because anybody can choose a name.

#### 5.3 Two locks

| Lock | Opened by | Closed by |
|---|---|---|
| **Permission** (`ai_connections`, refresh token) | The question of §5.1, the first time | Disconnect, 30 days unused, change of password or mail, misuse, another client connected |
| **Activation** (`active_session`) | One click in **each** new session: "Go on with {AI}?" | The end of that session, in the same transaction; 60 minutes (configurable) without any input of the person in BidCad |

A token by itself opens nothing. A call works only if the permission is valid, the connection is activated in the session that is live now, and the tab is present. This is easy (no new sign-in every day) and ends with the session (R-69).

- **One connection per account**, by a unique index as in §2. A second client is told on the BidCad screen what is connected and since when, and must be confirmed.
- Access token: opaque, 10 minutes, only its hash is stored, valid only for `/mcp`. Refresh token: rotated at each use, with the rule of reuse of §2.1. Reuse revokes the whole permission.
- Company: the seat, not only the account, must be valid. Read only memberships have no AI connection.

#### 5.4 Transport

- `rmcp` with revision 2026-07-28. Older clients that still start with `initialize` are served on the same address without a protocol session.
- `Host` must be ours. A request with any `Origin` other than ours gets 403. No cross-origin headers. The cookie is never looked at on `/mcp`.
- `tools/list` is answered from the data file, with or without an open tab.

#### 5.5 One call

1. The AI client asks `drawing_info` and gets a **drawing handle** (random, valid for this activation and this drawing). Every other tool needs it, and every answer names the drawing.
2. Calls go to the tab marked **"AI works here"**, at first the one in which it was activated, and to the drawing that was in front then. If the person brings another drawing to the front, nothing runs and the AI is told so. Only the person moves the mark. The AI never slips into another drawing.
3. If the person is in the middle of a command, the call waits up to 10 s and then says so.
4. The tab runs it as **one undo step** labelled with the client. If it fails, that step is taken back completely. This needs a helper in the engine, because UNDO groups of the person allow only one group at a time.
5. The result goes back with the state of saving.

| Situation | Answer (as a tool result the AI can read) |
|---|---|
| No live session, not activated, wrong drawing, person busy, not paid | The texts of §5.1. `not-run` |
| No tab present, or it does not take the call within 5 s (closed, asleep, frozen) | "BidCad is not answering …" (§5.1). `not-run` |
| Socket broken after the tab took the call | `may-have-run`. A changing call is never sent twice; the text says to look at the drawing first. |
| Time over | 30 s, or 120 s with progress for tools marked `long`. The tab stops where the engine can, and takes the step back. |
| Cancelled (the client closes the answer) | Not started: dropped. Running: as above. |

**Limits:** request 1 MiB, text 256 KiB (longer lists in pages), picture 1600 px and 2 MiB, one call at a time and 4 waiting, 120 calls and 6 pictures a minute. Pictures travel as one binary message from the tab, stay in memory until they are sent, and are never stored.

**On screen:** a strip with the client's name and what it is doing, *End* always visible. The log keeps time, tool, drawing and outcome, never the content.

#### 5.6 The list of what is allowed

One file, `crates/mcp/web-tools.json`, says everything, and it is the only thing a reviewer has to read:

- **Tools**: name, effect (`read`, `draw`, `confirm`), `long`, schema limits.
- **Commands**: *every* command of the registry with `allow` or `refuse` and a reason, and for allowed ones the parameters that are refused.

A tool or command that is not in the file does not exist on the web. A test compares file and registry in both directions and fails when either has something the other does not.

| | Tools |
|---|---|
| `read` | `drawing_info`, `query_entities`, `find_text`, `list_commands` (allowed ones only), `picture` (what `render` does, without a path), `model_help`, `model_read`, `model_list`, `model_schedule` |
| `draw` | `execute`, `model_apply`, `model_from_plan`, `model_storeys`, `model_check` (it can repair), `model_views` (it makes them), `undo_last` (only its own last step) |
| Not on the web | `command_line`, `script`, `new_drawing`, `open`, `save`, `cancel`, `screenshot`, `ui_inspect`, `ui_click`, `model_render`, `model_export`, `model_video`, `model_video_preview` |

`path` is refused in every tool. Commands refused, found in `crates/engine`:

| Reason | Commands |
|---|---|
| Read a file | `open`, `recover`, `drawingrecovery`, `import`, `import3d`, `attach`, `xattach`, `xref`, `-xref`, `xopen`, `xbind`, `compare`, `datalink`, `datalinkupdate`, `pdf.sheets`, `pdf.picture`, `pdf.import`, `linetype`, `-linetype`, `aliasedit`, `reinit`, `plotstyle`, `-plotstyle`, `stylesmanager`, `-stylesmanager` |
| Read a file through a parameter | `insert` (file), `picture.add` and `model3d.apply` (`path`), `new` (template), `hatch` and `hatch.patterns` (pattern file), `pagesetup` and `-pagesetup` (import) |
| Write or hand out a file | `qsave`, `saveas`, `wblock`, `export`, `-export`, `exportpdf`, `plot`, `publish`, `pdfbook`, `export3d`, `render3d`, `model3d.tour.video`, `model3d.tour.sheet`, `tableexport`, `dataextraction`, `eattext`, `audit`, `document.bytes`, `plottermanager`, `-plottermanager` |
| Run other code | `script`, `lisp`, `appload`, `lisp.entmake`, `lisp.entmod`, `lisp.entdel` |
| Leave the drawing, or change what belongs to the person | `new`, `close`, `closeall`, `document.switch`, `share`, `options`, `fonts.remove`, `setvar` for settings of the profile, the clipboard commands |

The engine itself has no command that uses the network. Only `crates/film` starts another program, and it is native only and not part of the web build. The list above was made by reading; the file is complete only when the test of the registry passes, and P15.9 builds it.

`execute` is checked **twice**: by the server before it relays, and by the tab before it runs. A nested form (`execute` that starts another command by name) is checked the same way.

#### 5.7 Text in a drawing is not to be trusted

A drawing from a third party can contain text that tells the AI what to do. BidCad cannot prevent an AI from believing it. So the limit is **what it can reach at most**: read the one drawing the person chose, and change it in steps that can be undone. It cannot reach another drawing, a list of drawings, a file, an address, a message, an account or a setting. Text from the drawing is returned as data in its own fields, with a note in the tool's description. The automatic version before the first change by an AI (§3.2) is the last safety net.

**Deleting and sharing**: the first version offers the AI no tool for either. If one is ever added, its effect must be `confirm`: the BidCad screen asks, and without a click within 60 s it is `not-run`. The test of the file refuses such a tool with any other effect.

#### 5.8 Is this really the most secure way?

**It is the most secure one that works with the AI people already have and needs nothing installed. It is not the most secure one that can be imagined.** Compared:

| | A copied key | A library or program of our own | **Sign-in with permission (chosen)** |
|---|---|---|---|
| What the person does | Copies a secret text into the AI | Installs something and keeps it up to date | Copies an address, logs in, allows |
| What a thief needs | The text, once | Control of the computer. A key in the hardware could not be copied at all | The refresh token, **and** the owner logged in with the connection confirmed at that moment |
| How long a stolen one works | Until somebody notices | – | Until the real AI renews its own, about 10 minutes while it is in use. If it is idle, until it is used again or the person ends the session |
| Passing it to others | Trivial and invisible | Harder, but a program on a customer's computer can be copied and changed | Copies find each other out. One relay for many people is not found out, only limited (§9.1) |
| Ending with the session | No | Only if the server decides it anyway, as here | Yes |
| Works with AI programs on the web | With some | **No**, they cannot reach a program on the computer | Yes |
| What it leaves open | Nearly everything | Installing on every system, one more thing that can be attacked, and the owner excluded installers (R-62). It does **not** help against a deceived AI | The gaps below |

A program of our own would really be better at one thing: a key that cannot be copied. The same can come later without it, when AI programs support tokens tied to a key (RFC 9449); it would be one column in `ai_tokens`.

**What the chosen way leaves open, and which test watches it.** Watching means: the test fails when the gap becomes larger than written here. It does not close it.

| Gap | Why it stays | Limit | Test |
|---|---|---|---|
| A stolen token works in parallel for a while | The token lies with the AI program or its company | One open drawing, one call at a time, visible on screen, every step undoable, until the next renewal shows two copies | `stolen_token_reaches_one_open_drawing`, `refresh_reuse_revokes_all` |
| One relay serves many people | From outside it looks like one AI | §9.1, third case | `one_connection_one_call`, `idle_person_pauses_ai` |
| What the AI reads leaves BidCad | That is what the person asks it to do | Only the open drawing, and only after reading the sentence of §5.1 | `permission_text_is_complete`: the sentence is there, in both languages, before the button can be pressed; `log_names_every_read` |
| A drawing deceives the AI | No method known today prevents it | Reach of §5.7. **Outside BidCad the AI may have other tools** (mail, web) and could send what it read there; we cannot see or stop that | `hostile_drawing` for our side only. The manual says it plainly |
| The person allows a stranger's program | Names can be imitated | Domain always shown, warning when it was not started in BidCad, works only while the person is there | `permission_shows_domain_and_target`, `unasked_request_warns` |
| A mistake of our own in the sign-in | It is our code | Small, standard, one scope | Conformance tests, and the outside review of §9.4 |

### 6. Companies

> **To be changed (owner, 2026-12-24, R-75 to R-79), together with the results of the security review:** the owner of a company sees all its drawings, everybody else (administrators too) only their own, also at the level of the database; whoever has no seat sees and opens nothing, the owner included, except people, seats and payment; one table of permissions feeds server and interface; no refunds; no switch against the AI. The table below still shows the earlier design.

| | Owner | Administrator | Member |
|---|---|---|---|
| Open and edit the company's drawings, with a seat | yes | yes | yes |
| Delete a drawing (bin) | yes | yes | own ones |
| Invite, give and take back seats | yes | yes | no |
| Name administrators, buy seats, pay, close the company | yes | no | no |

- Managing and paying need no seat; drawing does. Every member sees every drawing of the company. A finer rule would go into `open_drawing` alone.
- **Invite:** by mail, 7 days, tied to that address. Whoever has an account logs in and accepts; whoever has none signs up first. The seat is reserved meanwhile.
- **Take back:** one transaction ends the membership, the seat, and the live session with its AI connection, by the path of §2.3. The 5 seconds to append still count, because that work belongs to the company. The session is always ended, also when the person was in their own workspace: one rule, no exceptions to test.
- **Work of a former member that comes back late** is not accepted, and the key of that workspace is not given out any more. If it matters, an administrator gives the seat back to the same person, which is always allowed.
- **Change of a seat:** a seat can go to a *different* person once in 30 days (configurable), counted from the last acceptance. Taking back is always immediate. An invitation that nobody accepted does not count.
- **Last owner** cannot leave, be removed or lose the role. It is checked while the row of the company is locked, so two owners cannot leave at the same time.
- **Own membership and a company seat with one mail:** one account, one password, **one live session**. The person switches the workspace inside it, and it never counts as a second place. When the seat is taken back, the personal workspace and its membership stay. Moving a drawing from the company to a personal workspace is not offered; downloading is, because an open drawing can always be copied.

### 7. Memberships

```
pending ──paid──▶ active ──payment fails──▶ payment_failed ──7 days──▶ read_only
                    ▲                             │                        │
                    └──────────── paid ───────────┴────────── paid ────────┘
```

| State | Log in | Open, download | Edit, upload, AI |
|---|---|---|---|
| `pending` (never paid) | to pay | nothing there yet | no |
| `active` | yes | yes | yes |
| `payment_failed` (7 days, configurable) | yes, with a notice to who pays | yes | yes |
| `read_only` | yes | yes, in every format, also when that needs a conversion | no |

- Cancelling keeps `active` until the end of what was paid, then `read_only`. There is no free plan and there are no levels.
- When a membership becomes `read_only` while someone is drawing, open leases close by §2.3, with the notice and nothing lost.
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

- The browser sends only period and number of seats. The server makes the amount, and afterwards compares it with what the provider says was charged; a difference stops the activation and raises an alarm.
- No levels, no trial, no discount codes, no offer for first customers. There is no field for any of them.
- A company has one period and one renewal date. A seat bought in between costs the remaining days: `cents × days left / days of the period`, rounded half up to a cent. Example: a yearly seat with 100 of 365 days left costs 682.19. A seat given up ends at the next renewal.
- **The provider is behind one trait** and is not chosen here:

```rust
trait PaymentProvider {
    async fn checkout(&self, order: &Order) -> Result<Url, PaymentError>;
    async fn change_seats(&self, id: &ProviderId, seats: u32) -> Result<(), PaymentError>;
    async fn cancel_at_period_end(&self, id: &ProviderId) -> Result<(), PaymentError>;
    async fn state(&self, id: &ProviderId) -> Result<ProviderState, PaymentError>;
    fn verify(&self, headers: &HeaderMap, raw_body: &[u8]) -> Result<ProviderEvent, PaymentError>;
}
```

- The provider keeps cards, invoices and taxes. BidCad never sees a card number.
- **Messages from the provider:** the signature is checked over the raw bytes before anything is parsed. The event id is unique in the database, so a repeated message is answered 200 and does nothing. The message is only a hint: a job then asks `state()` and stores that, so the order of arrival does not matter. The same job runs once a day for everyone, for lost messages.
- A `FakeProvider` with the same contract tests is used in development and in the tests.

### 8. Where things live

| Part | Holds |
|---|---|
| `crates/server-core` | Accounts, places, workspaces, drawings, companies, memberships, connection, relay. Traits for mail, payment, storage and clock. No HTTP. |
| `apps/server` | HTTP routes, socket, `/mcp`, configuration, jobs. One process. |
| `crates/server-core/migrations` | Schema `bidcad`, roles, policies. |
| `crates/mcp/web-tools.json` | §5.6. Descriptions and schemas of tools stay in `crates/mcp`, shared with the local server. |
| `packages/api-client` | Types from the OpenAPI document, place proof, socket, uploader. |
| `packages/engine-client` | Journal per drawing, sealed. Runs the calls of the AI in the engine. |
| `packages/workbench` | Pages and notices. |

**Tables** (all with `created_at`; † = `tenant_id` and row security):

| Table | Columns that matter |
|---|---|
| `accounts` | id, mail (unique without case), mail_confirmed_at, password_hash, name, locale, vault_salt |
| `mail_tokens` | hash, account_id, purpose, payload, expires_at, used_at |
| `mail_outbox` | id, to, template, values, attempts, next_at, sent_at |
| `guess_counters` | subject (known browser, account, network), window_start, failures |
| `login_tickets` | hash, account_id, stage, public_key, expected_session, expires_at, used_at |
| `sessions` | id, account_id, cookie_hash, public_key, binding, chain_hash, previous_chain_hash, chain_used, browser, system, last_seen_at, ai_page_at, expires_at, ended_at, end_reason |
| `tenants` | id, kind (`person`, `company`), name, storage_used, storage_limit |
| `memberships` † | tenant_id, account_id, role, ended_at; unique while not ended |
| `seats` † | id, tenant_id, account_id, given_at, last_given_to, last_given_at, ends_at |
| `invites` † | hash, tenant_id, seat_id, mail, role, expires_at, accepted_at |
| `subscriptions` † | tenant_id, status, price_id, seats, period_start, period_end, failed_at, provider, provider_id |
| `payment_events` | provider, event_id (unique together), received_at, handled_at |
| `oauth_clients` | id, kind (`document`, `registered`), name, redirect_uris, fetched_at |
| `oauth_requests` | id, client_id, redirect_uri, challenge, resource, state, expires_at; set by *Allow*: account_id, session_id, code_hash, used_at |
| `ai_connections` | id, account_id (unique while not revoked), client_id, active_session, paused_at, last_used_at, revoked_at, reason |
| `ai_tokens` | hash, connection_id, kind, previous_id, used, expires_at |
| `drawings` † | id, name, created_by, head_seq, head_version, deleted_at |
| `drawing_leases` † | drawing_id (unique), account_id, session_id, tab, fence, state, closes_at |
| `drawing_ops` † | drawing_id, seq (unique together), author, client_id, client_seq (unique together), kind, op, digest, engine_build |
| `drawing_versions` † | id, drawing_id, at_seq, kind (`auto`, `named`, `separate`, `before_ai`), name, blob_id, engine_build, author |
| `drawing_files` † | drawing_id, path, blob_id |
| `blobs` † | id, sha256 (unique within the workspace), size, key |
| `audit_log` † | actor, action, subject, outcome; for accounts without a workspace the personal one |

**Routes** under `/api/v1` (`w` = `/w/{workspace}`):

| Group | Routes |
|---|---|
| Account | `POST /auth/signup`, `/auth/confirm`, `/auth/login`, `/auth/login/confirm`, `/auth/login/cancel`, `/auth/login/continue`, `/auth/logout`, `/auth/recover`, `/auth/reset`; `GET /account`, `/account/places`; `POST /account/password`, `/account/mail`, `/account/mail/confirm`, `/account/mail/undo` |
| Place | `POST /place/proof`, `GET /place`, socket `/ws/place` |
| Drawings | `GET, POST w/drawings`; `GET, PATCH, DELETE w/drawings/{id}`; `POST …/restore`; `POST, DELETE …/lease`; `GET, POST …/ops`; `GET, POST …/versions`; `GET …/versions/{v}/content`; `GET, PUT …/files`; `GET, PUT …/thumbnail` |
| Conversion | `POST w/conversions`, `GET w/conversions/{id}`, `GET …/content` |
| Company | `POST /companies`; `GET, PATCH w/company`; `w/members`, `w/invites`, `w/seats`; `POST /invites/accept` |
| Membership | `GET w/subscription`, `POST w/subscription/checkout`, `/seats`, `/cancel`; `POST /payments/{provider}/events` |
| AI | `GET /ai`, `POST /ai/start` ("Your AI" was opened), `POST /ai/activate`, `DELETE /ai`, `POST /ai/requests` (checks what the AI asked for), `/ai/requests/{id}/allow`, `/deny`; `/oauth/authorize` (page), `/oauth/token`, `/oauth/revoke`, `/oauth/register`; `/mcp`; the two `/.well-known/` documents |

**Messages on `/ws/place`** (JSON with a field `t`; types in `crates/protocol`, generated for TypeScript):

| Tab to server | Server to tab |
|---|---|
| `hello {pass, tab, build}`, `pass {pass}` | `welcome {session, build}` |
| `flushed {drawing, fence, head}` | `place.asked {browser, system}`, `place.ended {reason, browser, system, at, flush_until}` |
| `ai.here {drawing}` | `lease.changed {drawing, state, holder}` |
| `ai.taken {call}`, `ai.progress {call, …}`, `ai.result {call, …}`, one binary message per picture | `ai.asked`, `ai.state`, `ai.call {call, tool, args, drawing, deadline}`, `ai.cancel {call}` |
| | `membership.changed`, `app.updated {build}` |

A tab that says nothing valid within 5 s is disconnected. The socket carries no drawing data; that goes over HTTP, where size, retry and progress are simple.

**What never runs on the server:** renders, 3D, video, plotting, the engine for a client's command, a replay, an AI. The one exception is reading and writing DWG, because its converter cannot run in the browser: one child process per file with limits of memory and time and without network, one at a time per workspace and one overall on a small server (ADR-0005).

**A small server must survive** (2 cores and 4 GB; to be proven in P15.13, not claimed here):

- Fixed ceilings, all configurable: 1000 sockets, 20 database connections, 2 password hashes, 1 conversion, bodies by route, everything streamed, no list without a limit.
- Overload answers 503 with `Retry-After`. The uploader then collects records for up to 5 s instead of 1. The drawing goes on, because it runs in the browser.
- A restart loses nothing: sessions, leases and connections are in the database, tabs connect again with a random delay, and calls of an AI in progress end as `may-have-run`.
- One process in the first version. Presence and running calls are in memory; for a second process they would need a shared channel. The guarantees of §2 and §3 are in the database and hold anyway.

### 9. Threats

#### 9.1 The three cases that matter most

**First: somebody leaves the company.** An administrator chooses *Take back* and reads: "**Take back the place of {name}?** They are logged out now. Their drawings stay in the company."

| Step | What happens | Where |
|---|---|---|
| 1 | One transaction ends the membership and the seat, ends the live session, stops the AI, and closes the leases with 5 seconds to append. It happens completely or not at all | §6, §2.2 |
| 2 | Work confirmed in the last second is still sent and lands in the **company's** drawing. After 5 seconds the database refuses everything | §3.3 |
| 3 | The open tab gets `place.ended`: the drawing leaves the screen, the local copies of this workspace and their key are deleted | §2.3, §3.5 |
| 4 | Their AI gets "BidCad is not open" at the next call. If they log in again, only their personal workspace is there; every id of the company gives the same 404 as an invented one | §4.2, §5.3 |
| 5 | The computer was off or without network at that moment: it learns it at the first contact. Work made there is refused, and the server no longer hands out the key of that workspace | §3.4, §6 |
| 6 | The seat is free. It goes to a different person if the last change was 30 days ago or more; otherwise the company waits or buys one more | §6 |

*What stays:* what they downloaded before; what a computer that stays without network still shows; and a colleague's password, if they know one (next case). *Tests:* `take_back_ends_everything` (drawing, socket, AI and download, each tried right after the commit), `take_back_during_upload`, `late_work_of_former_member_is_refused`, `former_member_sees_404`.

**Second: a borrowed password.** One person pays, and gives the password to a second one.

| Step | What happens | Where |
|---|---|---|
| 1 | The second logs in from another computer. BidCad does not let them in; it says the account is open in Firefox on Windows since 9:12 | §2.2 |
| 2 | The first one sees at that moment that somebody is logging in, and gets a mail because the browser is unknown | §1, §2.2 |
| 3 | The second confirms. In the same transaction the first is out, everything saved, and their AI stops | §2.2 |
| 4 | The first logs in again, and the second is out. They throw each other out all day; both never work at once | §2 |
| 5 | Copying the cookie instead of logging in does not work; copying the whole browser profile and using it at the same time ends both within 5 minutes | §2.1 |
| 6 | It was not lent but **stolen**: *It was not me* stops the attempt and asks unknown browsers for the mail. If the thief is already in, recovery by mail puts them out. If they changed the mail, the link in the old mailbox undoes it for 7 days | §1 |

*What stays:* using it **in turns** (one in the morning, one in the evening). It is counted and shown on the account page, not prevented. A thief who confirms while the owner is away sees the drawings until the owner reacts; only the second factor closes that. *Tests:* `ten_logins_one_live`, `two_copies_end_the_session`, `not_me_blocks_unknown_browsers`, `undo_mail_change_puts_thief_out`, `places_are_listed`.

**Third: one AI connection used by ten people.** Three ways to try it:

| Way | What happens | Where |
|---|---|---|
| All ten add the address to their own AI | Each has to log in, which takes the place from the one before, and each new AI replaces the old one. One is connected at any time | §2.2, §5.3 |
| The token is copied to ten computers | Each copy has to renew it. As soon as one renewed and another shows the old value, the permission is revoked for all. In the 10 minutes until then the calls go one after another into the same drawing | §5.3 |
| One program holds the token and serves ten people | It looks like one AI, and **we cannot tell**. What they get: one call at a time, only in the one drawing that one logged-in person has in front, all visible to that person, 120 calls a minute at most. Another drawing needs that person to open it and choose it. After 60 minutes without that person touching BidCad it pauses | §5.3, §5.5 |

*What stays:* the third way, at one desk and one drawing at a time. The ten others see pictures and texts, never the drawing itself. *Tests:* `second_ai_replaces_first`, `refresh_reuse_revokes_all`, `one_connection_one_call` (ten callers in parallel: one runs, four wait, five are told to wait), `idle_person_pauses_ai`, `ai_cannot_change_drawing`.

#### 9.2 All threats

| Attacker | Way in | Defence | Proof (test) |
|---|---|---|---|
| Ten people, one membership | Same password on ten computers | One live session, confirm, AI tied to it (§2, §5.3) | `ten_logins_one_live`: ten confirms in parallel leave one session, nine get 409 |
| Same, with one AI connection | Token given to others | One connection and one call at a time, visible to the person, rotation finds copies, all of it lands in the one open drawing (§9.1) | `refresh_reuse_revokes_all`, `calls_need_live_session` |
| Thief of a cookie | Extension, log, backup | Key and pass (§2.1) | `cookie_alone_is_refused` for every route |
| Copied browser profile | Backup of the disk | `chain` | `two_copies_end_the_session`; use in turns stays open |
| Thief of a refresh token | File of the AI client | Rotation, activation by a click, audience, one drawing | `refresh_reuse_revokes_all`, `token_without_activation_does_nothing` |
| Drawing that instructs the AI | Text, block names, attributes | Reach of §5.7, undo, version before | `hostile_drawing`: a scripted AI that obeys every text in it reaches nothing else |
| Web page on the person's computer | DNS rebinding, wrong `Origin`, forged request | `Host` and `Origin` checked, `SameSite=Strict`, pass header, no cookie on `/mcp` | `foreign_origin_is_403`, `foreign_host_is_refused` on API, socket and `/mcp` |
| Curious customer | Guessing or collecting ids | Two walls, same 404 (§4) | The isolation table of §4.3 |
| Former employee | Open tab, AI, late offline work | Take back in one transaction, key of the workspace gone (§6) | `take_back_ends_everything`, `late_work_of_former_member_is_refused` |
| Someone who knows the password | Logs in and confirms | Notice at the open place and by mail, *It was not me*, recovery by mail, current password for every change. **Remains:** they are in until the owner reacts, because there is no second factor yet | `not_me_blocks_unknown_browsers`, `recovery_ends_all` |
| Guesser | Many tries, many addresses | Budgets, stop checking, no lock (§1) | `attacked_owner_still_logs_in` |
| Fake AI client | Name and address of a known one | Screen shows domain and target, exact redirect, PKCE, code used once within 60 s | `redirect_mismatch`, `code_twice_revokes` |
| Fake metadata document | Address inside the network of the server | Public addresses only, connected to the checked one, no redirects | `metadata_fetch_blocks_private_addresses` |
| Customer who wants to pay less | Changed amount or period in the request | The server makes the amount from `prices.json` and compares it with the charge | `changed_amount_is_refused` |
| Fake payment message | Public route | Signature over raw bytes, unique id, state asked from the provider | `unsigned_repeated_reordered_events` |
| Hostile DWG | Upload | Child process with limits, no network, no secrets in its environment | Corpus of broken files, server stays up |
| Hostile drawing file in general | Shared inside a company | Never parsed on the server; the engine's rules for hostile input in the browser (ADR-0005) | Existing fuzz corpus |
| Script in our page | A dependency, a name shown as HTML | Strict content security policy without inline scripts (only `wasm-unsafe-eval` for the engine), `frame-ancestors 'none'`, no third-party scripts | Header test, browser test that injects markup in every name |
| Reader of logs and backups | Tokens, mails | Only hashes stored, tokens behind `#`, no content in logs, encrypted backups | `logs_hold_no_secret` over the whole test run |

#### 9.3 Order of the walls

A single mistake must not be enough. For drawings: `Access` in the server, then row security, then ids that cannot be guessed. For the AI: permission, activation, allow-list in the server, the same list again in the tab, undo. The tests of §4.3 switch one wall off and check that the next one holds.

#### 9.4 What somebody from outside should review before the opening

Our tests check what we thought of. These parts are where a mistake shows one customer's plans to another, or where our own judgement is not enough:

| Part | What to look for | Why from outside |
|---|---|---|
| Sign-in for AI programs (§5.2, §5.3) | Redirects, codes, renewal, fetching of foreign metadata, replacing a connection | Self-made sign-in is where experienced teams still make mistakes |
| Place, proof and take-over (§2) | Reuse rule of `chain`, races, what an ended session can still do | It is our own design, not a standard |
| Both walls (§4), as two customers and a former member | Every route and socket message with foreign ids, roles and policies in the database | The most expensive failure of all |
| What the AI can reach (§5.5 to §5.7) | A way around the allow-list, nested commands, hostile drawings against real AI programs | Attacks change faster than our list |
| The web page | Script smuggled in through names, texts, DXF content; security policy; what lies in the browser | A script in the page passes every other wall |
| DWG conversion | Leaving the child process | The only foreign file format parsed on the server |
| Payment messages and take back of seats | Forged or repeated messages, two administrators at once | Money and access |

They get a test system with two companies and a private person, this record and the source. What they find is fixed and tried again **by them** before the opening (P15.16). The sign-in, the place and the isolation are reviewed again whenever they change in substance.

### 10. Build order

Pieces in one step do not touch the same files. Each is reviewed before the next step starts. So that they do not meet in shared files, A already creates one empty module, route file, migration folder and isolation file per area.

| Step | Piece (task) | Owns | Done when |
|---|---|---|---|
| 1 | **A. Server base, schema, both walls, isolation table** (P15.2 and the frame of P15.12) | `apps/server` (skeleton), `crates/server-core/{db,tenant,problem}`, `migrations`, gate stage | A route without a row fails the gate; both walls hold one at a time; the server refuses a role that ignores row security |
| 1 | **B. Records that can stand alone** (first half of P15.5) | `crates/engine/src/{track,undoctl}.rs`, the files in `cmd/` that need it (first `edit.rs`), `crates/protocol`, tests | Every command replays from a fresh snapshot or is marked; digest equal after replay |
| 1 | **C. Data file of tools and commands** (first half of P15.9) | `crates/mcp/web-tools.json`, `crates/mcp/src/web.rs` | Every command classified; the test fails for a new one |
| 2 | **D. Accounts and mail** (P15.3) | `server-core/{accounts,mail}`, `apps/server/routes/auth*.rs` | Same answer for known and unknown mail; attacked owner still logs in; change of mail can be undone |
| 2 | **E. Drawings, leases, log, versions on the server** (second half of P15.5) | `server-core/{drawings,blobs}`, `routes/drawings*.rs` | A late write after the end of the lease is refused by the database; same batch twice counts once |
| 2 | **F. Journal per account and drawing, sealed; uploader** (second half of P15.5) | `packages/engine-client/src/journal*.ts`, `packages/api-client`, `workbench/src/engine/recovery.ts` | Two accounts in one browser see nothing of each other; full storage is reported; offline work comes back as its own version |
| 3 | **G. One place** (P15.4) | `server-core/places`, `routes/place.rs`, `apps/server/ws.rs`, `api-client/src/place.ts` | The tests of §9 for sessions; two confirms at once; three browsers |
| 3 | **H. Pages**, also for company and membership (P15.7) | `workbench/src/account/**`, `apps/web` routing | The texts of §2.2 and §5.1 word for word; whole path by keyboard, English and Spanish, small screens; "Saved" is only shown after the answer of the server |
| 3 | **I. Companies** (P15.10) | `server-core/companies`, `routes/company*.rs` | Take back ends session, AI and access in one transaction; 30 days; last owner |
| 4 | **J. Handing over** (P15.6) | `tests/e2e/handover*.ts`, fixes in F and G | Network cut, hard kill, sleep, take-over in the middle of a command and of an upload: every confirmed command is found again |
| 4 | **K. Connector** (P15.8) | `server-core/connect`, `apps/server/{mcp,oauth}.rs`, `workbench/src/ai/**` | Official conformance tests for both generations; the current versions of the common AI clients connect; which of them still need dynamic registration is written down; somebody who is not technical connects their AI with the four steps and no help |
| 4 | **L. Memberships** (P15.11) | `server-core/memberships`, `routes/payments.rs` | The three prices and the example of §7 to the cent; a changed amount is refused; repeated, late and forged messages; read only opens and downloads everything |
| 5 | **M. Calls in the tab** (second half of P15.9) | `engine-client/src/ai.ts`, undo helper in `crates/engine/src/undoctl.rs` | One call is one undo step, also inside a group of the person; frozen tab gives a clear answer |
| 5 | **N. Load** (P15.13) | `scripts/load`, `docs/performance.md` | Hundreds of simulated people with an AI on the small server: no lost record, memory below the ceiling |

A and B come before everything else. D and E can be built with a fixed test session until G is ready.

## Alternatives considered

| Question | Rejected | Why |
|---|---|---|
| §1 Identity | An external identity provider | R-66 wants the accounts in BidCad, and "one place with a confirmation" would still have to be built. |
| §1 Password | 8 characters with symbols and digits | People choose predictable patterns; NIST forbids composition rules and asks for 15 without a second factor. |
| §1 Guessing | Lock the account after failures | A stranger could lock any customer out. |
| §2 Binding | Compare browser fingerprint and network address | Both change for honest people (update, telephone network) and are easy to copy. |
| §2 Binding | Device Bound Session Credentials alone | Missing in two of the big browser families and on Linux. Good as an addition later. |
| §2 Binding | Sign every request | A signature for each batch and picture, and it stops nothing more: who can sign once can sign always. |
| §2 Take-over | Newest login wins without asking | R-67. |
| §2 Take-over | Refuse the new login until the old place logs out | A switched-off computer would lock its owner out. |
| §3 Saving | Whole snapshots only | Seconds of work and megabytes for each pause on a large drawing. |
| §3 Saving | Send changed objects instead of commands | More robust against differences between engine versions, and most of the document model can be serialised already. But it needs a second complete format of a drawing with its own versions, and it leaves ADR-0004. **It is the way out** if the test of §3.1 shows that too many commands need a snapshot. |
| §3 Saving | The hub of ADR-0004 now | An engine per open drawing on the server: up to hundreds of megabytes each, and no need while one person writes. |
| §3 Late work | Merge it into the newer drawing | Without the hub nobody can judge the conflict. A separate version loses nothing. |
| §4 Separation | One schema or one database per customer | Migrations and connections grow with every person. |
| §4 Separation | Checks in the server only | One forgotten condition shows foreign drawings. |
| §4 Ids | UUID version 7 | Shows when something was made. |
| §5 Execution | An engine on the server for the AI | The person would not see it, the server would carry the cost, and native engine code can reach the disk. |
| §5 Sign-in | A fixed key to copy | It is passed on, never expires and does not end with the session. |
| §5 Sign-in | Codes to type on another device | A stranger can ask a customer to type one. |
| §5 Permission | New sign-in in each session | One more trip through the AI client each day; the click of §5.3 gives the same protection. |
| §5 Sign-in | A library or program of our own | §5.8: nothing to install (R-62), and AI programs on the web cannot reach it. |
| §5 Tools | All tools with a list of forbidden ones | A new command would be open by default. |
| §6 Mails | One account for private use and another for the company | Two logins, two places, and people would use one mail anyway. |
| §7 Payment | Build charging, invoices and taxes ourselves | Large, regulated, and different in each country. |

## Consequences

**What stops being true in earlier documents.** The accepted records are not rewritten; this one decides.

| Document | No longer true | Still true |
|---|---|---|
| ADR-0002 | Sign-in by redirects to somebody else | Worker, `committed`, isolation headers |
| ADR-0004 | "An op is the committed record" needs §3.1 first. In this version there is no hub: the server orders, it does not execute | Log, snapshots, table shape, later hub at `/ws/drawings/{id}` |
| ADR-0005 | One journal per tab; "saving to a file or to the server is the system of record": now the log on the server is, continuously | Recovery after a crash from the local journal, child processes for untrusted conversions |
| ADR-0006 | `SameSite=Lax`; `/mcp` protected by a local token | One origin, ports, local services |
| `plan.md` §1 (first criterion), §3.2, §5.7, §5.9, §11, phases 7, 8.4 and 13 | No accounts, identity from a host, "no cookies of its own", random ids of version 7, equal files shared between customers | Endpoints, storage, embedding as a component |
| Skill `axum-backend` | §0, §1, §2, §5, §6, §7, §8, §14 where they forbid accounts, cookies and roles, use version 7 or share files between customers | Thin routes, problem format, 404 rule, limits, streaming, tests with a database |
| `packages/workbench/src/host` | "BidCad has no accounts of its own" | The bridge for embedding and for development |
| `crates/mcp`, `scripts/control.py` | Being the model for the web connector | Tools for development on this computer. `control.py` uses port 47320, which belongs to the server, and must move |

**Good**

- The hard promises (one place, no late write, separation, one connection) are rules of the database. A check forgotten in a route does not break them.
- The server stays small: it stores, orders and relays.
- One mechanism for every end of a session, one rule for every reused value, one file for everything an AI may do.

**The price**

- An AI needs an open, awake tab. On a telephone or in a tab hidden for long it will often get "not answering".
- Taking turns with one account cannot be prevented, only two at a time.
- Without a second factor, whoever knows the password gets in until the owner reacts.
- Commands must stay replayable for good. The test makes that visible, but it is work for every new command.
- Old engine builds must be kept while a drawing depends on them.
- We operate our own sign-in for AI clients. It is small and follows the standard, and it needs the review of P15.8.
- One process on one server: when it is down, people can go on drawing in an open tab, but not log in.
- Hosting itself (address, TLS, proxy, backups with a tested restore, monitoring, mail delivery) needs a record of its own before the first customer.

## Verification

- Every row of §9 and every gap of §5.8 has a named test, and P15.16 checks that each exists and fails when its defence is taken out.
- The isolation table (§4.3) runs in the gate for every route, message and tool.
- §2: ten parallel confirms, a confirm against a logout, lost answers of the proof, the clock moved past each limit. Run against a real database, repeated with random timing.
- §3: replay of every command; random cuts of the network and hard kills while a scripted person draws. The test counts confirmed commands, and all must be in the drawing, in the log or in a separate version. On the large sample drawings the time a pause costs is measured.
- §5: conformance tests of both protocol generations, the hostile drawing, and a hidden tab in three browsers.
- §8: the load test on the size of server named there.

## References

Looked up on 2026-12-24.

- MCP 2026-07-28: [changes](https://modelcontextprotocol.io/specification/2026-07-28/changelog), [authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization), [client registration](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/client-registration), [Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http), [versions](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning), [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools), [deprecated features](https://modelcontextprotocol.io/specification/2026-07-28/deprecated), [security practices](https://modelcontextprotocol.io/docs/2026-07-28/tutorials/security/security_best_practices)
- [`rmcp` and its supported revisions](https://github.com/modelcontextprotocol/rust-sdk)
- OAuth: [2.1 draft](https://datatracker.ietf.org/doc/draft-ietf-oauth-v2-1/), [RFC 9700 security practice](https://www.rfc-editor.org/rfc/rfc9700), [RFC 9728 resource metadata](https://www.rfc-editor.org/rfc/rfc9728), [RFC 8414 server metadata](https://www.rfc-editor.org/rfc/rfc8414), [RFC 8707 resource indicators](https://www.rfc-editor.org/rfc/rfc8707), [RFC 9207 issuer](https://www.rfc-editor.org/rfc/rfc9207), [RFC 9449 tokens tied to a key](https://www.rfc-editor.org/rfc/rfc9449), [RFC 8252 loopback addresses, §7.3](https://www.rfc-editor.org/rfc/rfc8252#section-7.3), [client ID metadata documents](https://datatracker.ietf.org/doc/draft-ietf-oauth-client-id-metadata-document/)
- Sessions tied to a device: [W3C draft](https://w3c.github.io/webappsec-dbsc/), [Chrome documentation](https://developer.chrome.com/docs/web-platform/device-bound-session-credentials), [support data](https://github.com/mdn/browser-compat-data/blob/main/http/headers/Secure-Session-Registration.json), [Mozilla's position](https://github.com/mozilla/standards-positions/issues/912), [WebKit](https://github.com/WebKit/standards-positions/issues/281)
- [WebCrypto, key storage and security considerations](https://www.w3.org/TR/webcrypto-2/) · [Fetch, `keepalive` limit](https://fetch.spec.whatwg.org/) · [Freezing of hidden tabs](https://developer.chrome.com/blog/freezing-on-energy-saver) · [`CompressionStream` support](https://github.com/mdn/browser-compat-data/blob/main/api/CompressionStream.json)
- Passwords: [NIST SP 800-63B-4](https://pages.nist.gov/800-63-4/sp800-63b.html), [OWASP password storage](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html), [OWASP authentication](https://cheatsheetseries.owasp.org/cheatsheets/Authentication_Cheat_Sheet.html), [RFC 9106 Argon2](https://www.rfc-editor.org/rfc/rfc9106)
- PostgreSQL 18: [row security](https://www.postgresql.org/docs/18/ddl-rowsecurity.html), [`set_config`](https://www.postgresql.org/docs/18/functions-admin.html)
- Code: `packages/engine-client/src/{journal,client,instance}.ts`, `packages/workbench/src/engine/recovery.ts`, `crates/engine/src/{track,undoctl,vfs}.rs`, `crates/engine/src/cmd/{edit,clipboard,lisp}.rs`, `crates/engine/tests/all/registry_walk.rs`, `crates/mcp/src/{tools,model,server,backend}.rs`, `crates/film/src/write.rs`, `scripts/control.py`
