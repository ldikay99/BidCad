# States: what things go through

State of this document: 2026-12-25. Words as in the [glossary](glossary.md). How one gets from one state to the next is told step by step in [processes.md](processes.md).

**None of this can be used yet.** The database is written and keeps the states of session, membership, seat, invitation, subscription, order, pen, upload and drawing (P15.2a); those of closing and deleting come with P15.20b. The server program that moves things from one to the next is designed. Where the name in the database helps, it stands in `this type`.

| Thing | What it answers |
|---|---|
| [Session](#1-session) | Is the account logged in? |
| [Place](#2-place) | What does this browser show? How much is it trusted? |
| [Membership](#3-membership) | Does this person belong to this workspace? |
| [Subscription](#4-subscription) | Is it paid, and what may be done? |
| [Order](#5-order) | What has become of this purchase? |
| [Pen](#6-pen) | Who may write this drawing now? |
| [Upload](#7-upload) | Does this file count? |
| [Drawing](#8-drawing) | Is it there, whose is it, is it saved? |
| [AI connection](#9-ai-connection) | May this AI work now? |
| [Account](#10-account) | Can this person log in, and what is left when they go? |

## 1. Session

```mermaid
stateDiagram-v2
  state "Live, present" as Present
  state "Live, silent" as Silent
  state "Ended" as Ended
  [*] --> Present: logged in
  Present --> Silent: nothing heard for 2 minutes
  Silent --> Present: heard again
  Present --> Ended: any reason below
  Silent --> Ended: any reason below
  Ended --> [*]
```

- An account has **at most one live session**. The database does not take a second one.
- A login that finds a **present** session asks first. One that finds a **silent** one ends it without asking.
- A session never comes back to life. Logging in again makes a new one.

Why it ended decides what is still accepted from that place:

| Reason | Still accepted |
|---|---|
| Logged in elsewhere `taken_over` · logged out `logged_out` · 12 hours without activity `idle` · seat taken back `seat_taken` · other role `role_changed` · left the company `left` | Records for 5 seconds. One last upload for 10 minutes, as a separate version |
| Password recovered `recovered` · *It was not me* `not_me` · two copies of a browser found `two_copies` · ended by us `by_us` | Nothing. Somebody else may sit there. Honest work stays sealed in the browser and comes back as a separate version |

A subscription that is no longer paid does **not** end the session. It only takes away the right to edit.

Decided in [ADR-0009 §2.3](../adr/0009-web-accounts-sessions-and-ai.md#23-how-a-session-ends), [§2.4](../adr/0009-web-accounts-sessions-and-ai.md#24-presence-and-12-hours-without-activity).

## 2. Place

A place is the browser in which an account is logged in. Two things about it change: what it shows, and how much it is trusted.

### What the browser shows

```mermaid
stateDiagram-v2
  state "Login page" as Login
  state "Open elsewhere, go on here?" as Asked
  state "Open" as Open
  state "Open, without network" as Offline
  state "Only looking" as Looking
  state "Closed, sending the rest" as Rest
  state "Closed" as Closed
  [*] --> Login
  Login --> Open: right password
  Login --> Asked: open elsewhere
  Asked --> Login: cancel
  Asked --> Open: go on here
  Open --> Offline: no network
  Offline --> Open: network is back
  Offline --> Looking: 12 hours without contact
  Looking --> Open: network is back
  Open --> Rest: the session ends
  Rest --> Closed: all sent, or time is over
  Closed --> Login: log in again
```

The person at a place always sees one of these. "Without network" goes on drawing. If the session ended while there was no network, the place learns it when the network is back and goes from there to *Closed*. What could not be sent stays sealed in this browser.

### How much the browser is trusted

```mermaid
stateDiagram-v2
  state "Unknown" as Unknown
  state "New" as New
  state "Usual" as Usual
  state "Struck out" as Struck
  [*] --> Unknown
  Unknown --> New: first login here
  New --> Usual: 24 hours of use
  Unknown --> Usual: account confirmed or password recovered here
  New --> Usual: password recovered here
  New --> Struck: It was not me, pressed in an older one
  Usual --> Unknown: new password set elsewhere
```

| | Unknown | New | Usual |
|---|---|---|---|
| Logging in | Right password | Right password | Right password |
| Wrong tries are counted | For all unknown ones together | For this one alone | For this one alone |
| Opening drawings | – | 30 in 24 hours at full speed, then one a minute | At full speed |
| Changing the password or the mail address, buying more, inviting, giving a role, letting somebody go, leaving, passing on, closing the company, deleting the account | – | No | Yes |

A new password, changed or recovered, makes every other browser unknown again. The browser in which it was done is a usual one afterwards.

**A thief whom nobody notices for 24 hours sits at a usual browser from then on.** The mail about the new browser is what protects here. Changing the password helps also later: only the browser in which it is done stays a usual one.

*It was not me* works only against a browser that is younger than the one it is pressed in. A thief who is inside cannot use it against the owner.

Decided in [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts), [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

## 3. Membership

That a person belongs to a workspace. In their **personal workspace** a person is the owner from the first day to the last. The picture is about a company.

```mermaid
stateDiagram-v2
  state "Invited" as Invited
  state "In the company, no seat" as Without
  state "In the company, with a seat" as With
  state "Left" as Left
  [*] --> Invited: link sent
  Invited --> With: accepted, a seat was kept
  Invited --> Without: accepted, no seat
  Invited --> [*]: 7 days over, or withdrawn
  Without --> With: gets a seat
  With --> Without: seat taken back
  Without --> Left: leaves, or is sent away
  With --> Left: leaves, or is sent away
  Left --> [*]
```

| State | What they see | What they can do |
|---|---|---|
| Invited | The mail | Accept |
| No seat, member or administrator | The frame of the page: name of the company, name of the owner, own account | Ask the owner. An administrator also looks after people and seats, and sees no drawing |
| No seat, owner | All drawings of the company | Look, download, and decide about people and seats |
| With a seat | Own drawings; the owner all | Everything with them |
| Left | Only the personal workspace | – |

- An invitation also dies when the one who wrote it leaves or loses that role.
- **Everybody but the owner can leave by themselves.** Their drawings stay with the company and wait for the owner. The owner closes the company instead, or we pass it on to another owner.
- After paying stopped nobody is invited, no seat moves and no role changes. Memberships can still end.
- Another **role** (member, administrator) can be given by the owner at any time. It ends the live session of that person, so that no old right goes on.
- Whoever comes back is invited anew and finds no old drawings.

Decided in [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies), [§6.1](../adr/0009-web-accounts-sessions-and-ai.md#61-leaving-by-oneself-closing-a-company-deleting-an-account).

## 4. Subscription

What a workspace pays.

```mermaid
stateDiagram-v2
  state "Never paid" as Pending
  state "Paid" as Active
  state "Paid, renewal stopped" as Stopped
  state "Payment failed" as Failed
  state "Read only" as Reading
  state "Disputed" as Disputed
  state "Blocked" as Blocked
  [*] --> Pending: signed up
  Pending --> Active: first order paid
  Active --> Active: renewed
  Active --> Stopped: stop the renewal
  Stopped --> Active: taken back in time
  Stopped --> Reading: last day is over
  Active --> Failed: a charge fails
  Failed --> Active: paid
  Failed --> Reading: 7 days are over
  Active --> Disputed: the bank takes it back
  Disputed --> Active: paid
  Reading --> Active: paid
  Active --> Blocked: we end it, by hand
  Blocked --> Active: we begin it again, by hand
```

| State | In the database | Look and download | Edit, export, print, render, AI |
|---|---|---|---|
| Never paid | `pending` | Nothing is there but the page to pay | No |
| Paid | `active` | Yes | Yes |
| Paid, renewal stopped | `active`, with a note that it was stopped | Yes | Yes |
| Payment failed | `payment_failed` | Yes | Yes, for 7 days |
| Read only | `read_only` | Yes, what is theirs | No |
| Disputed | `disputed` | Yes, what is theirs | No |
| Blocked | `blocked` | Yes, what is theirs | No |

- "Yes" always needs a seat. The one exception is the owner of a company: without a seat they look and download, in every state but *never paid*.
- **Seats stay with their people** when paying stopped. If a new purchase has fewer, the owner chooses on the page to pay who keeps one.
- **Drawings are deleted in none of these states.** There is no date for it.
- **Blocked** is an account or company that we had to end ([N10](../legal/README.md#3-what-the-program-must-do-because-of-the-law)). It can follow on every state, not only on *paid*. No payment and no program lifts it, only we by hand.

Decided in [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions).

## 5. Order

One purchase: the first one, more seats, or a renewal.

```mermaid
stateDiagram-v2
  state "Open" as Open
  state "Failed" as Failed
  state "Cancelled" as Cancelled
  state "Expired" as Expired
  state "Paid" as Paid
  [*] --> Open: we write it
  Open --> Paid: the provider says so
  Open --> Failed: the charge did not work
  Failed --> Paid: Pay now, or a new try of the provider
  Failed --> Cancelled: replaced, or not wanted
  Open --> Cancelled: replaced, or not wanted
  Open --> Expired: the hour is over
  Expired --> Paid: paid late, nothing took its place
```

As long as nobody has paid, an order can fail, be cancelled or expire. **An order never goes back to open.** One that failed can still be paid as it is. If money arrives for one that failed, expired or was cancelled and cannot count any more, all of it goes back, and the order says *given back*.

Once an order is paid, what it says is not rewritten:

```mermaid
stateDiagram-v2
  state "Paid" as Paid
  state "Applied" as Applied
  state "Disputed" as Disputed
  state "Given back" as Back
  [*] --> Paid
  Paid --> Applied: seats and period are given
  Paid --> Back: the money goes back
  Paid --> Disputed: the bank takes it back
  Applied --> Disputed: the bank takes it back
  Disputed --> Applied: settled for us
  Disputed --> Back: the money stays away
  Applied --> Back: the money goes back
```

One arrow is left out: the bank can also open a dispute about money that went back already. The table that the database keeps is in [the notes of the migrations](../../crates/server-core/migrations/README.md#guards).

- Seats and period come **only** with *applied*, in one step, once.
- *Given back* means all of the money. If only a part went back, the order stays *applied*, with that amount in it.
- For each workspace at most one purchase is open at a time. A second page shows the same one.
- An order is cancelled, or expires, only after the provider has closed its page to pay. If it was paid already, it is applied and not cancelled.
- A payment for an **expired** order is checked with the provider. If nothing has taken its place, it is applied; otherwise all of it goes back.
- One that **failed** is treated in the same way.
- A payment for an order that is cancelled or finished, or for a period that is paid already, **changes nothing and goes back**, once. The same payment reported twice is no such case; nothing happens then.
- A purchase can be paid for one hour. A renewal is charged by itself, without a page. If that fails, *Pay now* opens a page for it.

Decided in [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions), [§8.2](../adr/0009-web-accounts-sessions-and-ai.md#82-nothing-happens-twice-r-88).

## 6. Pen

The right of one tab to write one drawing. Seen from the drawing:

```mermaid
stateDiagram-v2
  state "Free" as Free
  state "Held" as Held
  state "Closing" as Closing
  [*] --> Free
  Free --> Held: a tab has something to write
  Held --> Closing: goes to another drawing, or a right ends
  Held --> Free: not present for 2 minutes
  Held --> Free: session ended for safety, or drawing put in the bin
  Closing --> Free: last records in, or 5 seconds over
```

- A session holds **at most one** pen, a drawing has at most one. The database takes no second one.
- It moves by itself. The person never clicks for it, and drawing never waits for it, because steps are first written in the browser.
- *A right ends* means: seat, role, holder or payment has changed. That closes the pen in the same step.
- In *Closing* only the last records are taken. After it nothing is, and what comes then becomes a separate version.
- For a session that ended for safety there are no 5 seconds, and none for a drawing that is put in the bin.

Decided in [ADR-0009 §3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late).

## 7. Upload

```mermaid
stateDiagram-v2
  state "Open, parts arrive" as Open
  state "Next version" as Next
  state "Separate version" as Separate
  state "Refused" as Refused
  [*] --> Open: this tab has the pen
  Open --> Open: a part, also the same one again
  Open --> Next: complete, still has the pen
  Open --> Separate: complete, pen is gone
  Open --> Refused: wrong sum, too late, or ended for safety
  Next --> [*]
  Separate --> [*]
  Refused --> [*]: the bytes are deleted
```

- The bytes alone change nothing. Only the end decides.
- *Complete* means: every part is there, the sum is right, and the file is on the disk.
- After a session has ended an upload has 10 minutes. After an end for safety it has none.
- If the drawing was passed on meanwhile, the separate version is for the owner of the company alone.

Decided in [ADR-0009 §3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late), [§3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good).

## 8. Drawing

### Is it there?

```mermaid
stateDiagram-v2
  state "There" as There
  state "In the bin" as Bin
  state "Removed, bytes still kept" as Marked
  [*] --> There: made or brought in
  There --> Bin: deleted
  Bin --> There: restored
  Bin --> Marked: 30 days are over
  Marked --> [*]: up to 30 more days
```

Putting a drawing in the bin **closes its pen first**, in the same step, so nobody goes on writing in a drawing that is not there. There is one way to do it, and the server program has no other.

In the last state nobody can bring it back on the screen. The bytes wait only because a mistake of our own could not be undone otherwise.

### Whose is it?

```mermaid
stateDiagram-v2
  state "With a holder" as Held
  state "Waits with the owner" as Waits
  state "Is being prepared" as Prepared
  [*] --> Held: made by them
  Held --> Waits: the holder left
  Waits --> Prepared: given to somebody
  Held --> Prepared: given to somebody else
  Prepared --> Held: newest version is whole
```

The owner of the company sees it in every one of these states. It takes seconds to prepare: the newest version is put together, so that the receiver gets nothing of the past.

### Is it saved?

This is what the person reads above the drawing.

```mermaid
stateDiagram-v2
  state "Saved" as Saved
  state "Saving" as Saving
  state "Saving, no network" as Waiting
  state "Only looking" as Looking
  [*] --> Saved
  Saved --> Saving: a step
  Saving --> Saved: it is on our disk
  Saving --> Waiting: no answer
  Waiting --> Saving: network is back
  Waiting --> Looking: 12 hours without contact
  Looking --> Saving: network is back
```

"Saved" is never said before the server has it on the disk. If the work came back too late to go on top, a notice says that it is there as a separate version.

Decided in [ADR-0009 §3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work), [§6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies), [§10, S1](../adr/0009-web-accounts-sessions-and-ai.md#10-build-order).

## 9. AI connection

```mermaid
stateDiagram-v2
  state "Asks for permission" as Asks
  state "Works" as Works
  state "Waits for Go on" as Waits
  state "Ended" as Ended
  [*] --> Asks: the person added it in their AI
  Asks --> Works: Allow
  Asks --> [*]: do not allow, or no answer
  Works --> Waits: the session ends
  Waits --> Works: Go on, in the new session
  Works --> Ended: any reason below
  Waits --> Ended: any reason below
  Ended --> [*]
```

- **Two locks.** *Allow* is pressed once and opens the first. *Go on* is pressed in each new session and opens the second. An AI in *Waits* reaches nothing.
- **Ended** comes from: *End* or *Remove* by the person, 30 days without use, another AI that takes its place, a new or recovered password, or two copies of the permission.
- An ended connection does not come back. The AI is added anew.
- Even in *Works* a call only runs while the tab is present, the drawing is in front, and the person may use it.

What becomes of one call:

```mermaid
stateDiagram-v2
  state "Waits for its turn" as Turn
  state "Runs in the tab" as Runs
  state "Done" as Done
  state "Did not run" as Not
  state "May have run" as May
  [*] --> Turn
  Turn --> Runs: the tab takes it
  Turn --> Not: no tab, wrong drawing, no right
  Runs --> Done: one step
  Runs --> Not: failed or too long, taken back
  Runs --> May: the line broke
  Done --> [*]
  Not --> [*]
  May --> [*]
```

A call in *May have run* is never sent again by us. The AI is told to look at the drawing first.

Decided in [ADR-0009 §5.3](../adr/0009-web-accounts-sessions-and-ai.md#53-two-locks), [§5.5](../adr/0009-web-accounts-sessions-and-ai.md#55-one-call-and-no-rate-limit).

## 10. Account

```mermaid
stateDiagram-v2
  state "Not confirmed" as Unconfirmed
  state "Confirmed" as Confirmed
  state "Closed" as Closed
  state "Former person" as Former
  [*] --> Unconfirmed: signed up
  Unconfirmed --> Confirmed: the button behind the link
  Unconfirmed --> [*]: 30 days over, all of it goes
  Confirmed --> Closed: Delete my account
  Closed --> Former: emptied within the hour
  Former --> [*]: nothing names it any more
```

| State | Logging in | What is there |
|---|---|---|
| Not confirmed | Only to ask for a new link | Account and an empty workspace |
| Confirmed | Yes | Everything |
| Closed | No. It answers like an unknown address | Everything, seen by nobody |
| Former person | No. The address can sign up anew, and finds nothing | A number. Drawings of the own workspace for 30 more days, unseen, against a mistake of ours; orders and agreed texts for the times of the law; in a company the name at the steps |

- **After a leak** a confirmed account can carry a mark: the next login asks for a new password. In a usual browser it asks right after the old one, elsewhere only *Forgot password* leads on ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)).
- *Closed* cannot be taken back. That is why the page asks twice and offers the download first.
- The owner of a company has to close it first, or have it passed on by us.
- A **company** goes the same way: closed by its owner, unseen from that moment, deleted after 30 days, gone within 60.

Decided in [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts), [§6.1](../adr/0009-web-accounts-sessions-and-ai.md#61-leaving-by-oneself-closing-a-company-deleting-an-account). Step by step: [process 20](processes.md#20-an-account-is-deleted).
