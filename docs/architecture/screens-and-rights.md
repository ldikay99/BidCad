# Screens and rights

State: 2026-12-25. Words as in the [glossary](glossary.md). What happens behind a screen is told in [processes.md](processes.md), the states in [states.md](states.md).

**Built today is the drawing window without accounts**, with its start page, the page "not found" and the notice of a new build. **Every screen that needs an account is designed**, mostly in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md). This document decides nothing. Where no document says something, it reads **not decided**, and [section 7](#7-not-decided-or-in-contradiction) lists it.

| | |
|---|---|
| [1. Map of the screens](#1-map-of-the-screens) | [5. The messages](#5-the-messages) |
| [2. The screens one by one](#2-the-screens-one-by-one) | [6. Paid, payment failed, ended](#6-paid-payment-failed-ended) |
| [3. Rights](#3-rights) | [7. Not decided or in contradiction](#7-not-decided-or-in-contradiction) |
| [4. How page and server stay equal](#4-how-page-and-server-stay-equal) | |

---

## 1. Map of the screens

### A person alone

Designed, except the drawing window.

```mermaid
flowchart TB
  signup["Sign up"] --> confirm["Confirm mail"]
  confirm --> login["Log in"]
  login <--> forgot["Forgotten password"]
  login -->|"open elsewhere"| ask["BidCad is open<br/>elsewhere"]
  login -->|"never paid"| pay["Buy and pay"]
  login -->|"paid"| list["Drawings"]
  ask --> list
  pay --> list
  list --> draw["Drawing window"]
  draw --> history["History"]
  draw --> ai["Your AI"]
  list --> account["Account"]
  account --> subs["Subscription"]
```

One signs up, confirms the mail address and logs in. Whoever never paid sees the page to pay. Whoever paid sees their drawings. If BidCad is open at another place, a question comes first. A forgotten password leads back to logging in. From the list one opens a drawing, and from there its history and *Your AI*. The account holds the subscription.

### A company

Designed.

```mermaid
flowchart TB
  mail["Invitation mail"] --> accept["Accept, after signing<br/>up or logging in"]
  accept --> seat{"Seat?"}
  seat -->|"no"| none["No seat yet"]
  seat -->|"yes"| list["Drawings"]
  owner["Owner logs in"] --> list
  owner --> pay["Buy and pay"]
  owner --> subs["Subscription"]
  list --> people["People and seats"]
  list --> log["Company log"]
  people --> leaves["Somebody leaves"]
  leaves -->|"by an administrator"| waiting["Drawings that wait<br/>for the owner"]
```

An invited person accepts after signing up or logging in. Without a seat they see only the page "no seat yet". With a seat they see their drawings. The owner also buys, and looks after the subscription. Owner and administrators have *People and seats* and the log. When somebody leaves and an administrator does it, the drawings wait for the owner. How a company is founded is [not decided](#7-not-decided-or-in-contradiction).

### The drawing window

Built. The parts that need an account (who is connected, "Saved", history) are designed.

```mermaid
flowchart TB
  subgraph win["Drawing window"]
    top["Menu bar, quick access,<br/>file tabs"]
    tools["Tool sets"]
    canvas["Drawing area<br/>2D, 3D, or both"]
    dock["Layers, Blocks,<br/>Properties"]
    bottom["Command line and<br/>status bar"]
    top --> canvas
    tools --> canvas
    canvas --> dock
    canvas --> bottom
  end
  start["Start page, when no<br/>drawing is open"] --> canvas
  canvas --> three["3D panels over the view"]
  canvas --> timeline["Timeline"]
  top --> dialogs["Dialogs and the<br/>window for PDF plans"]
```

Menu bar and file tabs are at the top, the tool sets on the left, the drawing area in the middle. Layers, Blocks and Properties are on the right. The command line and the status bar (with the tabs for model and sheets) are at the bottom. With no drawing open, the start page lies over the drawing area. In the 3D view there are panels for making a model from a plan, components, materials, storeys, render, colour and tours, and a timeline below. Every side part can be closed and brought back (R-53). On small screens the parts become drawers and a bottom bar ([responsive.md](../design/responsive.md)).

---

## 2. The screens one by one

Rules for all designed screens:

- **Address:** only the two built ones are decided. Server routes (`/api/v1/…`) are not addresses of screens.
- **Without network:** BidCad cannot be **started** without network in the first version ([ADR-0009 §11](../adr/0009-web-accounts-sessions-and-ai.md#11-what-the-first-version-leaves-out)). An open drawing window goes on.
- **Server not reachable:** a page believes "log in", "not allowed" or "not found" only from an answer in BidCad's own form of error. Everything else means "try again" ([ADR-0011](../adr/0011-hosting.md), proposed).
- **Pressed twice:** one effect, the same answer ([R-88](../../REGLAS.md)).
- **Words:** `M…` points to [section 5](#5-the-messages).

### Sign up

Designed (P15.3, P15.7), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Somebody without an account, also somebody a company invited |
| **On it** | Name, mail address, password, country and state, the two boxes (M1). The page proposes four random words as a password, and pasting is allowed ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)). Links to the legal texts |
| **Can be done** | Sign up |
| **Leads to** | "Look into your mail" |
| **Empty** | The empty form |
| **Loading** | Not decided |
| **Without network** | Cannot be opened |
| **Refused** | Password too short, common, stolen or holding the own name. A country that is not served: a plain sentence, words not decided. A known mail address gets the **same answer** as a new one. Too many tries from one network |

### Confirm mail

Designed (P15.3), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | Not decided. The secret of the link stands behind `#` |
| **Who gets here** | After signing up; from the link in the mail; after a right password while not confirmed |
| **On it** | "Look into your mail"; on the page from the link one button; a way to ask for a new link |
| **Can be done** | Confirm (only the button uses the link); ask for a new link |
| **Leads to** | Log in. That browser counts as a usual one |
| **Empty** | Does not apply |
| **Loading** | Not decided |
| **Without network** | Not decided |
| **Refused** | Link older than 24 hours or used already: log in and ask for a new one. No session begins before confirming. After 30 days without it the account is deleted ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)) |

### Log in

Designed (P15.3, P15.4), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) and [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Everybody without a live session in this browser; after being logged out |
| **On it** | Mail address, password, *Forgot password*. No code (R-83). After being logged out, why (M4, M6) |
| **Can be done** | Log in |
| **Leads to** | BidCad is open elsewhere; or the drawings; or the page to pay if never paid; or "no seat yet". If an AI was connected, the question *Go on* (M13). From a new browser, M7 goes to the usual place and by mail |
| **Empty** | The empty form |
| **Loading** | Not decided. While the server is busy the page tries again. While it starts: M8 |
| **Without network** | Cannot log in |
| **Refused** | Wrong mail or password: one same answer. Too many tries: M2 |

### BidCad is open elsewhere

Designed (P15.4, P15.6), ADR-0009 [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Who gives the right password while another place is present |
| **On it** | Browser, system and since when (M3); one line more if a video is being made there |
| **Can be done** | *Go on here* or *Cancel* |
| **Leads to** | Go on: the drawings, and the other place is closed. Cancel: log in, nothing changed |
| **Empty** | Does not apply |
| **Loading** | Not decided |
| **Without network** | Not decided |
| **Refused** | The question is valid for 5 minutes. If the other place changed meanwhile, the question comes again with what is open now ([ADR-0009 §2.2](../adr/0009-web-accounts-sessions-and-ai.md#22-logging-in-when-the-account-is-open-elsewhere)) |

A place that was silent for 2 minutes is ended without this question (M5).

### BidCad was closed here

Designed (P15.4, P15.6), ADR-0009 [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | None of its own: the open page changes |
| **Who gets here** | The place whose session ended. Also "Somebody is logging in" shows here before that |
| **On it** | Who took over, and whether all work was saved (M4). The drawing is taken off the screen |
| **Can be done** | *Log in here again*; *It was not me* |
| **Leads to** | Log in; or a new password |
| **Empty** | Does not apply |
| **Loading** | While work is still on its way, M4 says so |
| **Without network** | The place learns of the end at its next contact |
| **Refused** | *It was not me* works only against a browser younger than this one. Words for other reasons of the end are not decided |

### Forgotten password

Designed (P15.3), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | Not decided. The secret of the link stands behind `#` |
| **Who gets here** | From *Forgot password* on the login; from the mail about a new login (*It was not me*) |
| **On it** | First the mail address; on the page from the link the new password |
| **Can be done** | Ask for the mail; set a new password |
| **Leads to** | Log in. The open session ends, the AI connection is revoked, this browser is the one known browser |
| **Empty** | The empty form |
| **Loading** | Not decided |
| **Without network** | Cannot be done |
| **Refused** | Unknown address: same answer as a known one. Link older than 30 minutes or used. At most 3 such mails an hour ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)) |

### Accept an invitation

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | Not decided. The secret of the link stands behind `#` |
| **Who gets here** | Who has the link, for one mail address |
| **On it** | A button to accept; sign up or log in first |
| **Can be done** | Accept |
| **Leads to** | Drawings if a seat was kept, else "no seat yet" |
| **Empty** | Does not apply |
| **Loading** | Not decided |
| **Without network** | Cannot be done |
| **Refused** | Older than 7 days, withdrawn, written for another address, or its writer has left or lost the role |

### No seat yet

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | A member or administrator of a company without a seat |
| **On it** | Name of the company, the own account, M9. The server sends no drawing and not the program |
| **Can be done** | Look at the own account; log out. An administrator also has *People and seats* |
| **Leads to** | Account |
| **Empty** | This is the empty screen |
| **Loading** | Not decided |
| **Without network** | Not decided |
| **Refused** | Every address of a drawing answers "not found" |

### Drawings

Designed (P15.7), [ADR-0009 §3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work). Today there is no list on a server: the start page below stands in its place.

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Whoever may look at something: with a seat, or the owner of a workspace |
| **On it** | The own drawings; the owner sees all drawings of the company. A small picture of each. Which other columns: not decided |
| **Can be done** | New, rename, put in the bin, restore (30 days), open |
| **Leads to** | Drawing window, history, account |
| **Empty** | Not decided |
| **Loading** | A drawing just passed on: M19. A new browser opens 30 different drawings in 24 hours at full speed, then one a minute ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)); words not decided |
| **Without network** | Not decided |
| **Refused** | A drawing of somebody else looks like one that does not exist. Without the right to edit, no new, rename, bin or restore |

### Drawing window

Built for one person without account. Designed: saving on the server, the pen ([ADR-0009 §3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work)), rights, the AI.

| | |
|---|---|
| **Address** | Today `/` |
| **Who gets here** | Today everybody. Designed: a session that may look at something |
| **On it** | See [the map](#the-drawing-window). Designed: "Saving" or "Saved", and notices |
| **Can be done** | Every command of the engine, by menu, tool, command line, shortcut or AI |
| **Leads to** | Dialogs; history; *Your AI* |
| **Empty** | The start page (M22), built |
| **Loading** | Built: the steps of starting the engine and of opening a file, with *Cancel* where it can be stopped |
| **Without network** | Built: "Offline" (M23). Designed: drawing goes on, "Saving" lasts; after 12 hours M17 |
| **Refused** | Built: the engine cannot start or the browser cannot draw (*Retry*); a file cannot be opened; a part fails (M25). Designed: no pen (M16); no room for another finished file (M21); right ended (section 4) |

### One drawing with its history

Designed (P15.5b, P15.7). *Undo* in the open drawing is built.

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Who may look. Also by *Undo* with nothing left to undo after opening again |
| **On it** | The steps with time, person or AI, and command. The last 1,000 one by one, before them every 200th ([ADR-0009 §3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good)). Separate versions (M18). A receiver sees only from the day of passing on |
| **Can be done** | Go through the states; *Use this one* (needs the right to edit): a new step on top, nothing deleted |
| **Leads to** | Back to the drawing window |
| **Empty** | Not decided |
| **Loading** | Not decided. M19 after passing on |
| **Without network** | Not decided |
| **Refused** | A state that cannot be opened: the last good one, with M20 |

### Look only

Designed (P15.5d). Today there are no rights, so there is no such screen.

| | |
|---|---|
| **Address** | The drawing window |
| **Who gets here** | (a) The owner without a seat while the company pays. (b) Everybody who may see it after paying stopped. (c) Who does not have the pen, because somebody else works there. (d) After 12 hours without contact |
| **On it** | The drawing. The tools for changing are not there ([processes 5](processes.md#5-open-a-drawing)) |
| **Can be done** | (a) and (b): move the view, layers on and off for oneself, measure, search. (b) also downloads as DXF |
| **Leads to** | History; drawings |
| **Empty** | Does not apply |
| **Loading** | As the drawing window |
| **Without network** | (d) M17 |
| **Refused** | The engine refuses every other command, from menu, command line, script or AI ([ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). A line that says why: only (c) M16 and (d) M17 have words |

### People and seats

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Owner and administrators of a company |
| **On it** | People with name, mail, role, since, seat; the owner also sees their drawings. Invitations. Seats. For the owner, the waiting drawings (M11). On the page of somebody leaving, M10 |
| **Can be done** | Invite, withdraw, give and take back a seat, somebody leaves. Only the owner: change roles, pass drawings on |
| **Leads to** | The page "somebody leaves"; buying more seats (owner) |
| **Empty** | Not decided |
| **Loading** | Not decided |
| **Without network** | Not decided |
| **Refused** | Inviting, roles, leaving and passing on ask the password again (passing on may take the key) and a browser that is not new. A seat goes to a different person once in 30 days. An administrator cannot touch the owner or another administrator. Words not decided |

### Company log

Designed (P15.10, P15.20b), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Owner and administrators |
| **On it** | When, kind, who, about whom, action, outcome, count. The owner also sees drawing, AI and reason, and times when we opened a drawing ([privacy 4](../legal/privacy.md#4-who-sees-it)). An administrator sees only the lines about people |
| **Can be done** | Read |
| **Leads to** | Not decided |
| **Empty, loading, without network** | Not decided |
| **Refused** | Members do not get here |

### Buy and pay

Designed (P15.11), [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions), [before paying](../legal/before-paying.md).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | A person for themselves; the owner of a company |
| **On it** | Month, quarter or year; a company: how many seats; state and postal address; price, tax and total; the text above the button and the two boxes ([M15](#5-the-messages)) |
| **Can be done** | *Pay {total}* or *Not now* |
| **Leads to** | The page of the payment provider, then BidCad; a mail as proof |
| **Empty** | The empty form. A second page shows the same open order |
| **Loading** | Not decided |
| **Without network** | Cannot be done |
| **Refused** | A box not ticked: the page says which. A country not served. Buying more asks for a usual browser; see [7](#7-not-decided-or-in-contradiction) for the password. An order not paid within an hour is over: begin again |

### Subscription

Designed (P15.11), [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions). On the screens of the legal texts it is *Account → Membership*.

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Everybody who belongs to a workspace; who pays is the owner |
| **On it** | Owner: state, price, seats, period, when a charge failed, when it ends, when it was stopped. Others: the state only. *Stop renewal* is visible without scrolling |
| **Can be done** | Owner: stop the renewal (M14), *Renew again*, buy seats |
| **Leads to** | Buy and pay; account |
| **Empty** | Never paid: the page to pay instead |
| **Loading, without network** | Not decided |
| **Refused** | Stopping is never refused to the owner: no password, no usual browser, in every state ([legal N2](../legal/README.md#3-what-the-program-must-do-because-of-the-law)) |

### Account

Designed (P15.3, P15.7), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) and [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Everybody logged in, also without a seat |
| **On it** | The places of the last 30 days; change password; whether to be told of a leak by mail; how many separate versions there are; log out |
| **Can be done** | Change password (current password, usual browser); give or take back the consent; log out |
| **Leads to** | Subscription; [closing the account](#closing-an-account) |
| **Empty** | Does not apply |
| **Loading, without network** | Not decided |
| **Refused** | A new browser cannot change the password; *Forgot password* is the way. Logging out with a render under way asks: wait or stop. With unsent work it offers to wait or to download |

### Your AI and the question

Designed (P15.8), [ADR-0009 §5](../adr/0009-web-accounts-sessions-and-ai.md#5-the-ai-connection).

| | |
|---|---|
| **Address** | *Your AI* is a menu entry. The question opens from `/oauth/authorize` |
| **Who gets here** | *Your AI*: who is logged in. The question: who is sent there by their AI program |
| **On it** | Four steps (M12); the question (M26); in each new session *Go on* (M13); in the drawing window a strip (M27) |
| **Can be done** | Copy the address; *Allow* or not; *Go on*, *Not now*, *Remove*; *End*, *Stop* |
| **Leads to** | Back to the drawing |
| **Empty** | No AI connected: the four steps |
| **Loading** | *Allow* works one second after the page is in front |
| **Without network** | Cannot be done |
| **Refused** | Not logged in: log in first (M12). Open elsewhere: that question first. Another AI connected: M28. Not paid, or no seat: M29 |

### Closing an account

**Not designed.** Only the [privacy text](../legal/privacy.md#7-deleting-your-account) promises it (P15.20b).

| | |
|---|---|
| **Address** | Not decided. The path is *Account → Delete my account* |
| **Who gets here** | Everybody for their own account; the owner also to delete the company |
| **On it** | It asks twice and offers the download first |
| **Can be done** | Delete the account. Also *Account → My data*: the account data as a file |
| **Leads to** | Not decided |
| **Empty, loading, without network, refused** | Not decided |

### Legal texts

Designed (P15.7, P15.20b). The texts are written; none goes online before what it promises is built.

| | |
|---|---|
| **Address** | Not decided |
| **Who gets here** | Everybody, also without an account. The privacy text is linked with the word "Privacy" from the first page |
| **On it** | [Terms](../legal/terms.md), [rules of use](../legal/acceptable-use.md), [privacy](../legal/privacy.md), [agreement on customer data](../legal/customer-data.md), each with version and date |
| **Can be done** | Read |
| **Leads to** | Back |
| **Empty, loading, without network, refused** | Not decided |

### Not found

Built.

| | |
|---|---|
| **Address** | Every address other than `/` |
| **Who gets here** | Today everybody. Designed: also who asks for something that is not theirs |
| **On it** | M24 |
| **Can be done** | Go back to the workbench |
| **Leads to** | `/` |
| **Empty, loading** | Nothing while the page loads |
| **Without network** | Not decided |
| **Refused** | "Not yours" and "does not exist" are the same answer |

### Being updated

Built: the notice in the status bar. Designed: the rest ([ADR-0011](../adr/0011-hosting.md), proposed).

| | |
|---|---|
| **Address** | None of its own |
| **Who gets here** | Who has a tab open, or logs in, while a new build arrives |
| **On it** | M30. No page reloads itself |
| **Can be done** | *Update and reload*, or go on working |
| **Leads to** | The same place, new build. Unsaved drawings can be restored |
| **Empty** | Does not apply |
| **Loading** | A person logging in or paying at that moment: M8. "Saving" takes longer |
| **Without network** | Does not apply |
| **Refused** | A page from an older build saves what it has and asks to be loaded again |

---

## 3. Rights

The source is [`crates/server-core/permissions.json`](../../crates/server-core/permissions.json), as it stood on 2026-12-25. **If this section and the file differ, the file counts.** Four rights: **look** (see it on the screen, history too), **download** (as a DXF file), **edit**, **use** (export, print, render, video, AI).

### On a drawing

A person stands to a drawing as **owner** of its workspace, or as its **holder** (the person it is with now). Who is in no line gets nothing.

| Who, on which drawing | Paid, or payment failed | Read only, disputed, blocked | Never paid |
|---|---|---|---|
| Owner with a seat, every drawing of the workspace | look, download, edit, use | look, download | nothing |
| Owner without a seat, every drawing of the workspace | look | look, download | nothing |
| Administrator or member with a seat, a drawing they hold | look, download, edit, use | look, download | nothing |
| Administrator or member with a seat, a drawing of another | nothing | nothing | nothing |
| Administrator or member without a seat, any drawing, also their own | nothing | nothing | nothing |

A person alone is the owner of their own workspace.

### In a company

The roles are owner, administrator and member. The file names the role; some lines are narrowed further by the database ([`0007_guard_rules.sql`](../../crates/server-core/migrations/0007_guard_rules.sql)).

| Action | Owner | Administrator | Member | Asked again |
|---|---|---|---|---|
| See the company | yes | yes | yes | – |
| See the subscription | all | state only | state only | – |
| Rename the company | yes | no | no | – |
| See people | yes, with their drawings | yes, without drawings | no | – |
| See, write, withdraw invitations | yes | yes, for members | no | Writing: password, usual browser |
| See, give, take back seats | yes | yes, not the owner's, not other administrators' | no | – |
| Somebody leaves | yes | yes, members and themselves | no | Password, usual browser |
| Change a role | yes | no | no | Password, usual browser |
| See waiting drawings | yes | no | no | – |
| Pass drawings on | yes | no | no | Usual browser, password or key |
| Read the log | everything | lines about people, no drawing, AI or reason | no | – |
| Stop the renewal, take it back | yes | no | no | Nothing |
| Buy | yes | no | no | Password, usual browser. First purchase: no usual browser |
| See an order | yes | no | no | – |

The file asks only for the role in these lines. It does not look at seat or payment.

### On a drawing, by operation

| Needs | Operations of the file |
|---|---|
| look | list, read, records, history, versions and their files, give the pen back, get the program folder `app` |
| edit | create, rename, bin, restore, take the pen, save records, start an upload |
| use | allow, activate and mark an AI, a call of an AI, get the program folder `use` |

Everybody logged in may also look at and change the own account, its places and password, create a company, accept an invitation and end an AI connection. Anybody may sign up, log in and recover a password.

### The four cases people ask about

- **No seat.** Sees no drawing, also not their own, and gets not even the program. The one exception is the owner of a company, who looks (R-80).
- **Stopped paying.** Opens and downloads what is theirs, and does not edit, export, print, render or use an AI (R-81). In a company that is every drawing for the owner, and the own ones for who has a seat. Drawings are not deleted.
- **The owner** sees every drawing of the company with its history (R-76). Without a seat they only look.
- **An administrator** sees no drawing of others. They look after people and seats. When an administrator sends somebody away, the drawings wait for the owner.

---

## 4. How page and server stay equal

Designed (R-78, [ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). Today there are no rights in the page.

1. **One file** says who may do what. The server reads it. The database gets a copy of its drawing lines; the server refuses to start if the two differ.
2. **The server sends, with every object, the operations this person may do on it** (`can`). The page shows exactly these and holds **no name of a role**.
3. **The page only hides. The server decides**, and the database checks again by itself. A call that was not offered is refused.
4. **The engine keeps to it too.** It gets the rights when it opens a drawing, and refuses what they do not allow, however it was started.
5. A changed page could edit its own copy of what it may look at. It could not save it, use the AI or see one drawing more.
6. Three tests are to hold this: server and database against the file; a browser that opens every screen as each kind of person; and a dozen sentences written by hand.

### When rights change while the page is open

| What changes | What the person sees |
|---|---|
| Logged in elsewhere | "Closed here" (M4). 5 seconds for the last records, 10 minutes for one upload |
| Seat taken back, role changed, left the company | The session ends, the drawing leaves the screen, a render stops. Words not decided |
| Password recovered, *It was not me*, two copies found | The same, and nothing more is accepted. Two copies: the person is told why, words not decided |
| The subscription becomes read only, disputed or blocked | The session stays. The pen closes after 5 seconds. The drawing is now "look only". The render under way finishes; the AI is told at its next call |
| A charge failed | Nothing changes for 7 days; who pays gets a notice |
| The drawing is passed on or put in the bin by another | It goes from the screen. Words not decided |
| Somebody else takes the pen | M16, and one looks on |

The times are those of [ADR-0009 §2.3](../adr/0009-web-accounts-sessions-and-ai.md#23-how-a-session-ends) and [§3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late). The socket tells the tab (`rights.changed`, `place.ended`, `drawing.gone`). A place without network learns it at its next contact and can write nothing meanwhile ([states 1](states.md#1-session)).

---

## 5. The messages

Words in quotes are fixed by the document linked. `{…}` is filled in by the program; where a decision shows example values, braces stand here instead. The longer ones follow the table, under their own headings. **M1, M14 and M15 are fixed by the legal texts, which count before every other wording.** M22 to M25 and the built part of M30 are what the program says today.

| | Screen | Words, and who fixes them |
|---|---|---|
| **M1** | Sign up | Two boxes, the second voluntary: [before paying, part 3](../legal/before-paying.md#3-when-signing-up-before-any-payment-also-for-people-a-company-invites), quoted below |
| **M2** | Log in | "Too many tries from browsers we do not know. Log in where you usually work, or choose *Forgot password*." [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) |
| **M5** | Log in | "BidCad was still open in … until {time}; work not sent there comes back when that computer connects" [§2.4](../adr/0009-web-accounts-sessions-and-ai.md#24-presence-and-12-hours-without-activity) |
| **M6** | Log in | "BidCad was closed after 12 hours without use. Everything is saved." [Log in] [§2.4](../adr/0009-web-accounts-sessions-and-ai.md#24-presence-and-12-hours-without-activity) |
| **M7** | Usual place and mail | "New login: {browser} on {system}, {date and time}. [It was not me]" [§1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) |
| **M8** | Log in, pay | "BidCad is starting, one moment" [ADR-0011](../adr/0011-hosting.md) (proposed) |
| **M9** | No seat | "You have no seat yet. Ask {owner}." [§6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies) |
| **M16** | Drawing window | "{name} is working on this drawing" [§3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late) |
| **M17** | Drawing window | "Connect to the internet to go on. Your work is kept." [§3.4](../adr/0009-web-accounts-sessions-and-ai.md#34-work-that-comes-back-late) |
| **M18** | Drawing window, history | "Work from {browser} on {system}, {date and time}", with *Open* and *Use this one* [§3.4](../adr/0009-web-accounts-sessions-and-ai.md#34-work-that-comes-back-late) |
| **M19** | Drawings | "This drawing is being prepared" [§3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good) |
| **M20** | Drawing window | "The last changes could not be opened. You see the drawing as it was at {time}." [§3.7](../adr/0009-web-accounts-sessions-and-ai.md#37-opening-a-drawing) |
| **M21** | Drawing window | "Please save the finished files first" [§3.5](../adr/0009-web-accounts-sessions-and-ai.md#35-what-stays-on-a-shared-computer) |
| **M22** | Start page | "Start a drawing or open one." and "Drag a DXF file here to open it." Built |
| **M23** | Status bar | "Offline", with "No connection. Drawing and saving to this device keep working." Built |
| **M24** | Not found | "Page not found", "The page you are looking for does not exist.", "Back to the workbench". Built |
| **M25** | A part that failed | "Something went wrong", "An unexpected error stopped this part of the interface.", *Retry*, *Copy details*. Built |

### M3 and M4: the two places

[ADR-0009 §2.2 and §2.3](../adr/0009-web-accounts-sessions-and-ai.md#22-logging-in-when-the-account-is-open-elsewhere).

M3, at the new place:

> **Your account is open somewhere else**
> {browser} on {system}, since {time}.
> You can only work in one place at a time. If you go on here, BidCad closes there. Everything is saved.
> **[Go on here]** [Cancel]

With a video under way there, one line more: "A video is being made there, {done} of {total} pictures. It goes on there, and the file stays on that computer."

M4, at the old place. First, while somebody logs in: "Someone is logging in to your account from {browser} on {system}", with *It was not me*. Then:

> **BidCad was closed here**
> Your account was opened in {browser} on {system} at {time}. All your work is saved.
> **[Log in here again]** [It was not me]

While something is on its way, the third sentence is instead: "Your last work is still being saved. Please leave this page open." If it could not be sent: "Some of your last work is still on this computer. Log in here again to bring it back."

### M10 and M11: somebody leaves

[ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

> **{name} leaves**
> Their seat goes to: [a person of the company / a new address / nobody yet]
> Their {number} drawings go to: [the same person / somebody else / stay with me]
> They are logged out now. Everything they saved stays in the company. **[Done]**

When an administrator does it, the second question is replaced by "Their drawings wait for {owner}, who passes them on." M11, for the owner:

> "{name} left. {number} drawings are waiting. {administrator} gave the seat to {new name} ({mail}, in the company since today). **[Give them to {new name}]** [Somebody else] [Keep them]"

### M1: signing up

> ☐ I am 18 or older and accept the Terms and the Rules of use. I have been shown the Privacy text.
>
> ☐ *If you like:* If data ever gets out, you may tell me by mail. (Without this tick we write to you by post or in another way the law allows. BidCad works the same.)

### M15: paying

The text above the button for month, quarter, year, company and a seat in the middle of a period: [part 1](../legal/before-paying.md#1-the-text-above-the-button). The page rules: [rules](../legal/before-paying.md#rules-for-the-page). The boxes and buttons: [part 2](../legal/before-paying.md#2-the-two-boxes).

> ☐ **I agree that my membership renews by itself and that I am charged {next_total} every {period} until I stop it.**
>
> ☐ I buy BidCad for my work or my company, not for household use. I accept the Terms, the Rules of use and the Agreement on customer data, and may do so for my company if I buy for one. I have been shown the Privacy text.

Buttons: `Pay {total}` and `Not now`.

### M14: stopping the renewal

[before paying, part 4](../legal/before-paying.md#4-stopping-the-renewal). The mails around paying: [part 5](../legal/before-paying.md#5-the-mails).

> **Stop the renewal?**
> You will not be charged again. Everything works until the end of {last_day}. After that you can open and download your drawings, but not change them. There are no refunds for the time that is left.
> **[Stop renewal]** [Keep it]

> **Done. You will not be charged again.** BidCad works for you until the end of {last_day}. We have sent you a mail as proof. [Renew again]

### M12, M13 and M26 to M29: the AI

All from [ADR-0009 §5.1](../adr/0009-web-accounts-sessions-and-ai.md#51-what-the-person-does-and-reads). `{AI}` is the name the program gives itself, `{domain}` where it comes from, `{address}` where the answer goes.

M12, *Your AI*:

> **Use your own AI on this drawing**
> 1. Copy this address. `https://…/mcp` **[Copy]**
> 2. In the settings of your AI, add a new connection and paste the address.
> 3. Log in to BidCad if it asks you.
> 4. Choose **Allow**, and come back here.
>
> Keep BidCad open while your AI works. **[Show me how]**

Above the login, if needed: "Log in to connect {AI}."

M26, the question:

> **Allow {AI} to work on your drawing?**
>
> **It can** see the drawing you have open, and draw in it. BidCad keeps the drawing as it was before.
> **It cannot** open your other drawings or the files of your computer, and it cannot delete or share a drawing.
>
> **What {AI} reads of your drawing is sent to the company of that AI.** What happens to it there is decided by your agreement with that company, not by BidCad.
>
> It works only while BidCad is open and you are logged in. You can end it at any time.
> Asked by: **{domain}**
>
> **[Allow]** [Do not allow]

One line more when it applies:

- "The answer goes to **{address}**, which is not the same. If you do not know it, choose **Do not allow**."
- "The answer goes to a program on your computer (**{address}**). Allow it only if you have just connected it yourself."
- "You did not start this in BidCad. If somebody sent you a link, choose **Do not allow**."

M13, in a new session: "**Go on with {AI}** ({domain})**?** It can see this drawing and draw in it. What it reads is sent to the company of that AI. **[Go on]** [Not now] [Remove]"

M27, above the drawing: "**{AI} is connected to this drawing.** Try asking it: "What do you see in my drawing?" **[End]**". While it works: "{AI} is drawing … **[Stop]**". With another drawing in front: "{AI} works on *{drawing}*. **[Work on this one instead]**"

M28, another AI asks: "**{Old AI} is already connected.** Only one AI can work with your account at a time. If you allow {New AI}, {Old AI} is disconnected. **[Use {New AI}]** [Keep {Old AI}]"

M29: not paid, "Your AI can work again when the subscription is paid." Owner without a seat: "Your AI can work here when you have a seat of your own."

What the AI itself is told stands in the same table of §5.1.

### M30: a new build

Built: "A new version is ready. Unsaved drawings can be restored after the reload." with *Update and reload*. Designed: "A new version is ready", with a button ([ADR-0011](../adr/0011-hosting.md), proposed).

---

## 6. Paid, payment failed, ended

The three states an owner cares about. **Ended** is `read_only`: after 7 days without a paid charge, or after the last day of a stopped renewal. A disputed payment and a blocked account give the same rights at once ([states 4](states.md#4-subscription)). A stopped renewal is still **paid** until the last day.

| Screen or action | Paid | Payment failed (7 days) | Ended |
|---|---|---|---|
| Drawings | All as usual | All as usual | Open and download what is theirs. No new, rename, bin, restore |
| Drawing window | Edit, with a seat | Edit, with a seat | Look only |
| Export, print, render, video | Yes, with a seat | Yes, with a seat | No. One under way finishes |
| Your AI | Yes, with a seat | Yes, with a seat | No (M29) |
| History | Look; *Use this one* with the right to edit | The same | Look only |
| Download as DXF | With a seat | With a seat | With a seat; the owner also without |
| People and seats, log | As section 3 | As section 3 | Not decided |
| Subscription | State, *Stop renewal* | State and the day of the failed charge; mail to who pays with a link to pay; *Stop renewal* | Paying again brings everything back |
| Buy and pay | More seats | Not decided | Buy again |

"With a seat" holds for each person. The owner of a company without a seat only looks while it is paid. A workspace that **never paid** sees nothing but the page to pay.

---

## 7. Not decided or in contradiction

Listed, not solved here. Line numbers are of 2026-12-25.

### In contradiction

1. **Password at the first purchase.** `permissions.json` line 66 asks password and usual browser for every order, and its note lifts only the usual browser. [processes.md](processes.md#11-buy) line 486 says the first purchase asks neither. [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) line 526 names "buying more".
2. **The no-seat screen.** ADR-0009 line 744 shows "Ask {owner}" and says in the next sentence that the server sends no names of people. `permissions.json` line 48 lets a member read the company without the accounts.
3. **The right to download.** ADR-0009 line 528 says routes and engine make the difference to look. No operation of `permissions.json` asks for `download`, so only the engine can.
4. **Menu entry.** [before-paying.md](../legal/before-paying.md) lines 30 and 90 and [terms.md](../legal/terms.md) line 65 say *Account → Membership*. [glossary.md](glossary.md) line 14 says subscription, and [processes.md](processes.md#14-stop-the-renewal) line 553 writes *Subscription*. The legal words count until changed.
5. **The sentence about the AI before buying.** before-paying.md line 56 ends with "You cannot switch this off." ADR-0009 line 761 does not.
6. **Sign up.** [processes.md](processes.md#1-sign-up) lines 41 and 51 ask for the state. `permissions.json` line 10 and [legal N10](../legal/README.md#3-what-the-program-must-do-because-of-the-law) ask for country and state.
7. **Change of the mail address.** `TAREAS.md` line 245 (P15.3) includes it. ADR-0009 line 1270 leaves it out of the first version.
8. **No technical word.** ADR-0009 §5.1 says "MCP" appears on no screen (line 541). The address to copy ends in `/mcp` (line 546).
9. **What the AI can do.** The question (ADR-0009 line 559) says it can see and draw. §5.7 also lets it start renders, videos and exports.
10. **DWG, built text.** `packages/workbench/src/engine/Notices.tsx` line 39 says opening DWG needs the server. ADR-0009 line 1025 reads DWG in the browser and never on the server.
11. **Start without network, built text.** `apps/web/src/pwa/PwaStatus.tsx` line 19 says BidCad starts without a connection. ADR-0009 line 1274 leaves that out of the first hosted version.
12. **Promised, with no operation.** *My data*, *Delete my account*, *Delete the company* ([privacy.md](../legal/privacy.md) lines 92, 101 and 107), correcting the own name (line 93), and giving up a seat ([terms.md](../legal/terms.md) line 45) have no operation in `permissions.json`.

### Not decided

1. The address of every screen with an account, and what `/` shows to somebody not logged in.
2. The list of drawings: columns, order, search, the bin, how a file from the computer becomes a drawing there. What *New*, *Open*, *Save*, *Save as* and "Save changes?" mean once the server saves everything.
3. How a company is founded, and where a person switches between workspaces (ADR-0009 §6 only says they can).
4. Words for empty, loading, without network and refused on most designed screens.
5. Words when a session ends for another reason than a take-over, and a line that says why one only looks. `can` says what, not why, and what `rights.changed` carries is not written.
6. Whether owner and administrators may still invite, give seats and pass drawings on after paying stopped. The file asks only for the role; R-81 says no change of any kind.
7. Whether seats stay after a subscription ended. The file asks for a seat; ADR-0009 §7 says "if they had a seat".
8. Where a failed charge is paid: the mail has `{pay_link}`, no screen or operation for it is named. The words of M14 fit a paid subscription, but stopping works in every state.
9. An administrator without a seat: R-80 speaks of "only the menu of the page", [states 3](states.md#3-membership) and the file let them look after people.
10. A member cannot leave a company by their own wish: only owner and administrators have that operation. What deleting an account does to the membership is not written.
11. Closing a company: ADR-0009 §6 gives it to the owner, no operation and no screen exist.
12. Where a person alone reads their log, and where a member sees that we opened one of their drawings ([privacy 4](../legal/privacy.md#4-who-sees-it)).
13. Where the notices of [legal N12](../legal/README.md#3-what-the-program-must-do-because-of-the-law) stand, and whether new terms must be accepted again.
14. The answer "open elsewhere" also carries when the place was last seen; the words of M3 do not show it.
15. What *Show me how* shows.
