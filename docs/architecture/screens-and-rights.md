# Screens and rights

State: 2026-12-25. Words as in the [glossary](glossary.md). What happens behind a screen is told in [processes.md](processes.md), the states in [states.md](states.md).

**Built today is the drawing window without accounts**, with its start page, the page "not found" and the notice of a new build. **Every screen that needs an account is designed**, mostly in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md). This document decides nothing; it shows what was decided elsewhere. [Section 7](#7-what-is-still-open) lists the little that is open.

| | |
|---|---|
| [1. Map of the screens](#1-map-of-the-screens) | [5. The messages](#5-the-messages) |
| [2. The screens one by one](#2-the-screens-one-by-one) | [6. Paid, payment failed, ended](#6-paid-payment-failed-ended) |
| [3. Rights](#3-rights) | [7. What is still open](#7-what-is-still-open) |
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

One signs up, confirms the mail address and logs in. Whoever never paid sees the page to pay. Whoever paid sees their drawings. If BidCad is open at another place, a question comes first. A forgotten password leads back to logging in. From the list one opens a drawing, and from there its history and *Your AI*. The account holds the subscription, the own activity, *My data*, *Create a company* and *Delete my account*.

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

An invited person accepts after signing up or logging in. Without a seat they see only the page "no seat yet". With a seat they see their drawings. The owner also buys, and looks after the subscription. Owner and administrators have *People and seats* and the log. When somebody leaves and an administrator does it, the drawings wait for the owner. A company is founded in the account of a person, with *Create a company*. Whoever belongs to more than one workspace chooses above the list of drawings which one it shows.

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

- **Address:** decided in [ADR-0009 §8.1](../adr/0009-web-accounts-sessions-and-ai.md#81-tables-routes-messages). Today only `/` exists, and it is the drawing window. Server routes (`/api/v1/…`) are not addresses of screens.
- **Every screen has words for four cases:** nothing there yet, loading, no network, refused. Where no fixed words stand below, the task that builds the screen writes them, in the way of the ones in [section 5](#5-the-messages).
- **Without network:** BidCad cannot be **started** without network in the first version ([ADR-0009 §11](../adr/0009-web-accounts-sessions-and-ai.md#11-what-the-first-version-leaves-out)). An open drawing window goes on.
- **Server not reachable:** a page believes "log in", "not allowed" or "not found" only from an answer in BidCad's own form of error. Everything else means "try again" ([ADR-0011](../adr/0011-hosting.md), proposed).
- **Refused:** the server says why with one word (section 4), and the page makes a sentence of it.
- **Pressed twice:** one effect, the same answer ([R-88](../../REGLAS.md)).
- **Notices that we owe** ([N12](../legal/README.md#3-what-the-program-must-do-because-of-the-law)): new terms or privacy text, the protection service switched on or off, a leak, "choose a new password". They stand in a line at the top of every page with an account, from the next login on.
- **Words:** `M…` points to [section 5](#5-the-messages).

### Sign up

Designed (P15.3, P15.7), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | `/sign-up` |
| **Who gets here** | Somebody without an account, also somebody a company invited |
| **On it** | Name, mail address, password, country and state, the two boxes (M1). The page proposes four random words as a password, and pasting is allowed ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)). Links to the legal texts |
| **Can be done** | Sign up |
| **Leads to** | "Look into your mail" |
| **Empty** | The empty form |
| **Loading** | Words with the screen |
| **Without network** | Cannot be opened |
| **Refused** | Password too short, common, stolen or holding the own name. A country that is not served: a plain sentence. A known mail address gets the **same answer** as a new one. Too many tries from one network |

### Confirm mail

Designed (P15.3), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | `/confirm`. The secret of the link stands behind `#` |
| **Who gets here** | After signing up; from the link in the mail; after a right password while not confirmed; to confirm a new mail address |
| **On it** | "Look into your mail"; on the page from the link one button; a way to ask for a new link |
| **Can be done** | Confirm (only the button uses the link); ask for a new link |
| **Leads to** | Log in. That browser counts as a usual one |
| **Empty** | Does not apply |
| **Loading** | Words with the screen |
| **Without network** | The button works again when the network is back |
| **Refused** | Link older than 24 hours or used already: log in and ask for a new one. No session begins before confirming. After 30 days without it the account is deleted ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)) |

### Log in

Designed (P15.3, P15.4), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) and [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | `/log-in`. `/` shows the same to whoever is not logged in |
| **Who gets here** | Everybody without a live session in this browser; after being logged out |
| **On it** | Mail address, password, *Forgot password*. No code (R-83). After being logged out, why (M4, M6) |
| **Can be done** | Log in |
| **Leads to** | BidCad is open elsewhere; or the drawings; or the page to pay if never paid; or "no seat yet". New terms that wait for a yes come first, and after a leak a new password. If an AI was connected, the question *Go on* (M13). From a new browser, M7 goes to the usual place and by mail |
| **Empty** | The empty form |
| **Loading** | While the server is busy the page tries again. While it starts: M8 |
| **Without network** | Cannot log in |
| **Refused** | Wrong mail or password: one same answer. Too many tries: M2 |

### BidCad is open elsewhere

Designed (P15.4, P15.6), ADR-0009 [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | None of its own: the login page changes |
| **Who gets here** | Who gives the right password while another place is present |
| **On it** | Browser, system, since when and when it was last seen (M3); one line more if a video is being made there |
| **Can be done** | *Go on here* or *Cancel* |
| **Leads to** | Go on: the drawings, and the other place is closed. Cancel: log in, nothing changed |
| **Empty** | Does not apply |
| **Loading** | Words with the screen |
| **Without network** | The question stays, and *Go on here* works when the network is back, within the 5 minutes |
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
| **Refused** | *It was not me* works only against a browser younger than this one. For the other reasons of an end the page has a sentence of its own (section 4) |

### Forgotten password

Designed (P15.3), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts).

| | |
|---|---|
| **Address** | `/recover`. The secret of the link stands behind `#` |
| **Who gets here** | From *Forgot password* on the login; from the mail about a new login (*It was not me*) |
| **On it** | First the mail address; on the page from the link the new password |
| **Can be done** | Ask for the mail; set a new password |
| **Leads to** | Log in. The open session ends, the AI connection is revoked, this browser is the one known browser |
| **Empty** | The empty form |
| **Loading** | Words with the screen |
| **Without network** | Cannot be done |
| **Refused** | Unknown address: same answer as a known one. Link older than 30 minutes, counted from the sending of the mail, or used. At most 3 such mails an hour, and a limit for the day ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)) |

### Accept an invitation

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | `/invite`. The secret of the link stands behind `#` |
| **Who gets here** | Who has the link, for one mail address |
| **On it** | A button to accept; sign up or log in first |
| **Can be done** | Accept |
| **Leads to** | Drawings if a seat was kept, else "no seat yet" |
| **Empty** | Does not apply |
| **Loading** | Words with the screen |
| **Without network** | Cannot be done |
| **Refused** | Older than 7 days, withdrawn, written for another address, or its writer has left or lost the role. The company has stopped paying |

### No seat yet

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | `/drawings`, which shows this instead of the list |
| **Who gets here** | A member or administrator of a company without a seat |
| **On it** | Name of the company, name of its owner, the own account, M9. The server sends no other name, no drawing and not the program |
| **Can be done** | Look at the own account; leave the company; log out. An administrator also has *People and seats* |
| **Leads to** | Account |
| **Empty** | This is the empty screen |
| **Loading** | Words with the screen |
| **Without network** | Words with the screen |
| **Refused** | Every address of a drawing answers "not found" |

### Drawings

Designed (P15.7), [ADR-0009 §3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work). Today there is no list on a server: the start page below stands in its place.

| | |
|---|---|
| **Address** | `/drawings`, the bin `/drawings/bin`. `/` leads here when logged in |
| **Who gets here** | Whoever may look at something: with a seat, or the owner of a workspace |
| **On it** | The own drawings; the owner sees all drawings of the company. For each a small picture, **name, when it was changed, size** (of the newest version with its files), and in a company **the holder**. Last changed first. A search by name. Above the list the workspace, for whoever has more than one |
| **Can be done** | **New** makes a drawing on the server at once. **Add a file** makes one from a file of the computer. Open, rename, download, put in the bin. In the bin: restore, for 30 days |
| **Leads to** | Drawing window, history, account |
| **Empty** | *New* and *Add a file* |
| **Loading** | A drawing just passed on: M19. A new browser opens 30 different drawings in 24 hours at full speed, then one a minute ([ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)), and says so |
| **Without network** | A drawing that is open goes on. The list cannot be loaded |
| **Refused** | A drawing of somebody else looks like one that does not exist. Without the right to edit, no new, rename, bin or restore, and a line says why |

### Drawing window

Built for one person without account. Designed: saving on the server, the pen ([ADR-0009 §3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work)), rights, the AI.

| | |
|---|---|
| **Address** | Today `/`. Designed: `/d/{drawing}` |
| **Who gets here** | Today everybody. Designed: a session that may look at something |
| **On it** | See [the map](#the-drawing-window). Designed: "Saving" or "Saved", and notices |
| **Can be done** | Every command of the engine, by menu, tool, command line, shortcut or AI. Designed: *Save* sends what waits and can give the state a name; *Save as* makes a second drawing; "Save changes?" comes only while something could not be sent ([process 4](processes.md#4-working-and-saving)) |
| **Leads to** | Dialogs; history; *Your AI* |
| **Empty** | The start page (M22), built |
| **Loading** | Built: the steps of starting the engine and of opening a file, with *Cancel* where it can be stopped |
| **Without network** | Built: "Offline" (M23), and a sentence that says BidCad starts without a connection. That will not be true for the hosted BidCad and changes with it (P15.4 or P15.16). Designed: drawing goes on, "Saving" lasts; after 12 hours M17 |
| **Refused** | Built: the engine cannot start or the browser cannot draw (*Retry*); a file cannot be opened; a part fails (M25). A sentence says that DWG needs the server; it changes with P15.14, because DWG is read in the browser. Designed: no pen (M16); no room for another finished file (M21); right ended (section 4) |

### One drawing with its history

Designed (P15.5b, P15.7). *Undo* in the open drawing is built.

| | |
|---|---|
| **Address** | `/d/{drawing}/history` |
| **Who gets here** | Who may look. Also by *Undo* with nothing left to undo after opening again |
| **On it** | The steps with time, person or AI, and command. The last 1,000 one by one, before them every 200th ([ADR-0009 §3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good)). Versions with a name. Separate versions (M18). A receiver sees only from the day of passing on |
| **Can be done** | Go through the states; give a version a name; *Use this one* (needs the right to edit): a new step on top, nothing deleted |
| **Leads to** | Back to the drawing window |
| **Empty** | A new drawing has one state: the start |
| **Loading** | Words with the screen. M19 after passing on |
| **Without network** | The history cannot be loaded; the drawing goes on |
| **Refused** | A state that cannot be opened: the last good one, with M20 |

### Look only

Designed (P15.5d). Today there are no rights, so there is no such screen.

| | |
|---|---|
| **Address** | The drawing window |
| **Who gets here** | (a) The owner without a seat while the company pays. (b) Everybody who may see it after paying stopped. (c) Who does not have the pen, because somebody else works there. (d) After 12 hours without contact |
| **On it** | The drawing. The tools for changing are not there ([processes 5](processes.md#5-open-a-drawing)) |
| **Can be done** | Move the view, layers on and off for oneself, measure, search, **download as DXF** |
| **Leads to** | History; drawings |
| **Empty** | Does not apply |
| **Loading** | As the drawing window |
| **Without network** | (d) M17 |
| **Refused** | The engine refuses every other command, from menu, command line, script or AI ([ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). A line says why, from the word the server sends (section 4): (a) seat, (b) payment, (c) M16, (d) M17 |

### People and seats

Designed (P15.10), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | `/w/{workspace}/people` |
| **Who gets here** | Owner and administrators of a company, also without a seat |
| **On it** | People with name, mail, role, since, seat; the owner also sees their drawings. Invitations. Seats. For the owner, the waiting drawings (M11). On the page of somebody leaving, M10 |
| **Can be done** | Invite, withdraw, give and take back a seat, somebody leaves. Only the owner: change roles, pass drawings on, give up a bought seat for the next renewal, close the company |
| **Leads to** | The page "somebody leaves"; buying more seats (owner) |
| **Empty** | Only the owner is there: *Invite* |
| **Loading** | Words with the screen |
| **Without network** | Nothing can be changed |
| **Refused** | Inviting, roles, leaving and passing on ask the password again (passing on may take the key) and a browser that is not new. A seat goes to a different person once in 30 days. An administrator cannot touch the owner or another administrator. After paying stopped only memberships can end: no inviting, no seats, no roles, no passing on |

### Company log

Designed (P15.10, P15.20b), [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies).

| | |
|---|---|
| **Address** | `/w/{workspace}/activity` |
| **Who gets here** | Owner and administrators |
| **On it** | When, kind, who, about whom, action, outcome, count. The owner also sees drawing, AI and reason, and times when we opened a drawing ([privacy 4](../legal/privacy.md#4-who-sees-it)). An administrator sees only the lines about people |
| **Can be done** | Read |
| **Leads to** | People and seats; a drawing, for the owner |
| **Empty, loading, without network** | Words with the screen |
| **Refused** | Members do not get here. What concerns themselves they read under [*My activity*](#my-activity) |

### Buy and pay

Designed (P15.11), [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions), [before paying](../legal/before-paying.md).

| | |
|---|---|
| **Address** | `/account/subscription/buy` |
| **Who gets here** | A person for themselves; the owner of a company |
| **On it** | Month, quarter or year; a company: how many seats; state and postal address; price, tax and total; the text above the button and the two boxes ([M15](#5-the-messages)). With fewer seats than there are people with one: who keeps a seat |
| **Can be done** | *Pay {total}* or *Not now* |
| **Leads to** | The page of the payment provider, then BidCad; a mail as proof |
| **Empty** | The empty form. A second page shows the same open order |
| **Loading** | Words with the screen |
| **Without network** | Cannot be done |
| **Refused** | A box not ticked: the page says which. A country not served. **Buying more seats** asks for the password and a usual browser. The first purchase, and beginning again after paying stopped, ask for neither. An order not paid within an hour is over: begin again |

### Subscription

Designed (P15.11), [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions). The texts for customers still write *Account → Membership*; they change with this screen (P15.11).

| | |
|---|---|
| **Address** | `/account/subscription`. Links in mails lead here |
| **Who gets here** | Everybody who belongs to a workspace; who pays is the owner |
| **On it** | Owner: state, price, seats, period, when a charge failed, when it ends, when it was stopped. Others: the state only. *Stop renewal* is visible without scrolling |
| **Can be done** | Owner: stop the renewal (M14), *Renew again*, buy seats, give up a seat. After a failed charge **Pay now**, which leads to the page of the provider |
| **Leads to** | Buy and pay; account |
| **Empty** | Never paid: the page to pay instead |
| **Loading, without network** | Words with the screen |
| **Refused** | Stopping is never refused to the owner: no password, no usual browser, in every state ([legal N2](../legal/README.md#3-what-the-program-must-do-because-of-the-law)) |

### Account

Designed (P15.3, P15.7), [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts) and [§2](../adr/0009-web-accounts-sessions-and-ai.md#2-one-place-at-a-time).

| | |
|---|---|
| **Address** | `/account` |
| **Who gets here** | Everybody logged in, also without a seat |
| **On it** | The own name and mail address; the places of the last 30 days; change password; whether to be told of a leak by mail; how many separate versions there are; log out |
| **Can be done** | Correct the name; change the mail address or the password (password, usual browser); *Create a company*; leave a company (password, usual browser); *My data*, the account data as a file (password, usual browser); give or take back the consent; log out |
| **Leads to** | Subscription; [*My activity*](#my-activity); [closing the account](#closing-an-account) |
| **Empty** | Does not apply |
| **Loading, without network** | Words with the screen |
| **Refused** | A new browser cannot change password or mail address; *Forgot password* is the way. Logging out with a render under way asks: wait or stop. With unsent work it offers to wait or to download |

### My activity

Designed (P15.7, P15.20b), [ADR-0009 §8.1](../adr/0009-web-accounts-sessions-and-ai.md#81-tables-routes-messages).

| | |
|---|---|
| **Address** | `/account/activity` |
| **Who gets here** | Everybody logged in |
| **On it** | What happened in the own account and workspace, and **each time we opened a drawing this person holds**, with the reason ([privacy 4](../legal/privacy.md#4-who-sees-it)). In a company only the lines about oneself |
| **Can be done** | Read |
| **Leads to** | Account |
| **Empty, loading, without network** | Words with the screen |
| **Refused** | Nothing about other people is shown; the owner reads the [company log](#company-log) |

### Your AI and the question

Designed (P15.8), [ADR-0009 §5](../adr/0009-web-accounts-sessions-and-ai.md#5-the-ai-connection).

| | |
|---|---|
| **Address** | `/account/ai`, also from the menu entry *Your AI*. The question opens from `/oauth/authorize` |
| **Who gets here** | *Your AI*: who is logged in. The question: who is sent there by their AI program |
| **On it** | Four steps (M12), and under *Show me how* the steps for an AI program in general, with the address to copy and a link to the manual; the question (M26); in each new session *Go on* (M13); in the drawing window a strip (M27) |
| **Can be done** | Copy the address; *Allow* or not; *Go on*, *Not now*, *Remove*; *End*, *Stop* |
| **Leads to** | Back to the drawing |
| **Empty** | No AI connected: the four steps |
| **Loading** | *Allow* works one second after the page is in front |
| **Without network** | Cannot be done |
| **Refused** | Not logged in: log in first (M12). Open elsewhere: that question first. Another AI connected: M28. Not paid, or no seat: M29 |

### Closing an account

Designed (P15.20b; the company P15.10), [ADR-0009 §6.1](../adr/0009-web-accounts-sessions-and-ai.md#61-leaving-by-oneself-closing-a-company-deleting-an-account), [privacy text](../legal/privacy.md#7-deleting-your-account). What happens behind it: [process 20](processes.md#20-an-account-is-deleted).

| | |
|---|---|
| **Address** | None of its own: *Account → Delete my account*; for a company at the end of *People and seats* |
| **Who gets here** | Everybody for their own account; the owner for the company |
| **On it** | It asks twice, offers the download first, and says what goes, what stays and that nothing is paid back |
| **Can be done** | Delete the account; close the company. Password and usual browser |
| **Leads to** | Logged out, the login page. A mail says it is done |
| **Empty, loading** | Words with the screen |
| **Without network** | Cannot be done |
| **Refused** | The owner of a company: close it first, or let us pass it on. A new browser |

### Legal texts

Designed (P15.7, P15.20b). The texts are written; none goes online before what it promises is built.

| | |
|---|---|
| **Address** | `/terms`, `/privacy`, `/rules`, `/customer-data` |
| **Who gets here** | Everybody, also without an account. The privacy text is linked with the word "Privacy" from the first page |
| **On it** | [Terms](../legal/terms.md), [rules of use](../legal/acceptable-use.md), [privacy](../legal/privacy.md), [agreement on customer data](../legal/customer-data.md), each with version and date |
| **Can be done** | Read. When a new version waits for a yes: accept it, or look and download until then |
| **Leads to** | Back |
| **Loading, without network** | Words with the screen |
| **Empty, refused** | Does not apply |

### Not found

Built.

| | |
|---|---|
| **Address** | Today every address other than `/`. Designed: every one that is not in the list of [ADR-0009 §8.1](../adr/0009-web-accounts-sessions-and-ai.md#81-tables-routes-messages) |
| **Who gets here** | Today everybody. Designed: also who asks for something that is not theirs |
| **On it** | M24 |
| **Can be done** | Go back to the workbench |
| **Leads to** | `/` |
| **Empty, loading** | Nothing while the page loads |
| **Without network** | As built: the page itself is in the browser |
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

The source is [`crates/server-core/permissions.json`](../../crates/server-core/permissions.json), with the changes decided on 2026-12-25 that P15.2b brings into it ([ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). **When they are in, the file counts before this section.** Three rights: **look** (see it on the screen, its history too, and download it as DXF), **edit**, **use** (export, print, render, video, AI).

### On a drawing

A person stands to a drawing as **owner** of its workspace, or as its **holder** (the person it is with now). Who is in no line gets nothing.

| Who, on which drawing | Paid, or payment failed | Read only, disputed, blocked | Never paid |
|---|---|---|---|
| Owner with a seat, every drawing of the workspace | look, edit, use | look | nothing |
| Owner without a seat, every drawing of the workspace | look | look | nothing |
| Administrator or member with a seat, a drawing they hold | look, edit, use | look | nothing |
| Administrator or member with a seat, a drawing of another | nothing | nothing | nothing |
| Administrator or member without a seat, any drawing, also their own | nothing | nothing | nothing |

A person alone is the owner of their own workspace. **Whoever may open a drawing may download it.** It is no right of its own: what is shown has to be sent, so nobody could hold such a line.

### In a company

The roles are owner, administrator and member. The file names the role; some lines are narrowed further by the database ([`0007_guard_rules.sql`](../../crates/server-core/migrations/0007_guard_rules.sql)).

| Action | Owner | Administrator | Member | Asked again | After paying stopped |
|---|---|---|---|---|---|
| See the company | yes | yes | yes | – | yes |
| See the subscription | all | state only | state only | – | yes |
| Rename the company | yes | no | no | – | yes |
| See people | yes, with their drawings | yes, without drawings | no | – | yes |
| See and withdraw invitations | yes | yes, for members | no | – | yes |
| Write an invitation; accept one | yes | yes, for members | accept | Writing: password, usual browser | **no** |
| See seats | yes | yes | no | – | yes |
| Give a seat, take it back | yes | yes, not the owner's, not other administrators' | no | – | **no** |
| Give up a bought seat at the next renewal | yes | no | no | – | does not apply |
| Send somebody away | yes | yes, members | no | Password, usual browser | yes |
| Leave by oneself | no | yes | yes | Password, usual browser | yes |
| Change a role | yes | no | no | Password, usual browser | **no** |
| See waiting drawings | yes | no | no | – | yes |
| Pass drawings on | yes | no | no | Usual browser, password or key | **no** |
| Read the log of the company | everything | lines about people, no drawing, AI or reason | no | – | yes |
| Stop the renewal, take it back | yes | no | no | Nothing | does not apply |
| Buy the first time, or begin again; *Pay now* | yes | no | no | Nothing | **yes** |
| Buy more seats | yes | no | no | Password, usual browser | no, begin again |
| Close the company | yes | no | no | Password, usual browser | yes |

These lines look at the role and not at the seat. So **an administrator without a seat** looks after people as before and sees no drawing.

### On a drawing, by operation

| Needs | Operations of the file |
|---|---|
| look | list, read, records, history, versions and their files (that is the download too), give the pen back, get the program folder `app` |
| edit | create, rename, bin, restore, take the pen, save records, start an upload, give a version a name |
| use | allow, activate and mark an AI, a call of an AI, get the program folder `use` |

Everybody logged in may also look at the own account, its places and its activity; correct the name; change password and mail address; get *My data*; create a company; accept an invitation; end an AI connection; delete the account. Anybody may sign up, log in and recover a password.

### The four cases people ask about

- **No seat.** Sees no drawing, also not their own, and gets not even the program. The one exception is the owner of a company, who looks and downloads (R-80).
- **Stopped paying.** Opens and downloads what is theirs, and does not edit, export, print, render or use an AI (R-81). In a company that is every drawing for the owner, and the own ones for who has a seat. Drawings are not deleted.
- **The owner** sees every drawing of the company with its history (R-76). Without a seat they look and download, and change nothing (R-80).
- **An administrator** sees no drawing of others. They look after people and seats, also without a seat of their own. When an administrator sends somebody away, the drawings wait for the owner.

---

## 4. How page and server stay equal

Designed (R-78, [ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78)). Today there are no rights in the page.

1. **One file** says who may do what. The server reads it. The database gets a copy of its drawing lines; the server refuses to start if the two differ.
2. **The server sends, with every object, the operations this person may do on it** (`can`). The page shows exactly these and holds **no name of a role**. Beside it stands **why** something is not there, as one word: `session`, `terms`, `payment`, `seat`, `holder` or `role`. The page makes a sentence of it. For what is not theirs there is no reason, only "not found".
3. **The page only hides. The server decides**, and the database checks again by itself. A call that was not offered is refused.
4. **The engine keeps to it too.** It gets the rights when it opens a drawing, and refuses what they do not allow, however it was started.
5. A changed page could edit its own copy of what it may look at. It could not save it, use the AI or see one drawing more.
6. Three tests are to hold this: server and database against the file; a browser that opens every screen as each kind of person; and a dozen sentences written by hand.

### When rights change while the page is open

| What changes | What the person sees |
|---|---|
| Logged in elsewhere | "Closed here" (M4). 5 seconds for the last records, 10 minutes for one upload |
| Seat taken back, role changed, left the company | The session ends, the drawing leaves the screen, a render stops. A sentence says which of the three it was |
| Password recovered, *It was not me*, two copies found | The same, and nothing more is accepted. Two copies: the person is told why |
| The subscription becomes read only, disputed or blocked | The session stays. The pen closes after 5 seconds. The drawing is now "look only", and the line says that it is the payment. The render under way finishes; the AI is told at its next call |
| A charge failed | Nothing changes for 7 days; who pays gets a notice |
| The drawing is passed on or put in the bin by another | It goes from the screen, and a sentence says so |
| Somebody else takes the pen | M16, and one looks on |

The times are those of [ADR-0009 §2.3](../adr/0009-web-accounts-sessions-and-ai.md#23-how-a-session-ends) and [§3.3](../adr/0009-web-accounts-sessions-and-ai.md#33-one-pen-and-nobody-writes-late). The socket tells the tab (`rights.changed` with the same word for why, `place.ended` with its reason, `drawing.gone`). The sentences are written with the screens (P15.7, P15.10, P15.11). A place without network learns it at its next contact and can write nothing meanwhile ([states 1](states.md#1-session)).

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
> {browser} on {system}, since {time}, last seen at {time}.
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

*Show me how* gives the steps for an AI program in general, with the address to copy and a link to the manual. "MCP" stands only there and in the address.

Above the login, if needed: "Log in to connect {AI}."

M26, the question:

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

One line more when it applies:

- "The answer goes to **{address}**, which is not the same. If you do not know it, choose **Do not allow**."
- "The answer goes to a program on your computer (**{address}**). Allow it only if you have just connected it yourself."
- "You did not start this in BidCad. If somebody sent you a link, choose **Do not allow**."

M13, in a new session: "**Go on with {AI}** ({domain})**?** It can see this drawing, draw in it, and make renders, videos and exports of it on this computer. What it reads is sent to the company of that AI. **[Go on]** [Not now] [Remove]"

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
| Download as DXF | With a seat; the owner also without | The same | The same |
| People and seats, log | As section 3 | As section 3 | Look; send away or leave. No inviting, no seats, no roles, no passing on |
| Subscription | State, *Stop renewal*, give up a seat | State and the day of the failed charge; **Pay now**, also by the link in the mail; *Stop renewal* | Paying again brings everything back |
| Buy and pay | More seats | More seats | Begin again. With fewer seats than before, who keeps one |

"With a seat" holds for each person, and seats stay with their people after paying stopped. The owner of a company without a seat looks and downloads in all three. A workspace that **never paid** sees nothing but the page to pay.

---

## 7. What is still open

The contradictions and gaps that stood here were settled on 2026-12-25; the answers are in the sections above and in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md). What is left:

- **For the owner to confirm:** R-80 says that an owner without a seat "only looks". It is read here as "changes nothing", so downloading is included, because the [agreement on customer data](../legal/customer-data.md) promises it at any time.
- **Texts for customers that have to follow** the screens stand in one list: [docs/legal, part 8](../legal/README.md#8-texts-for-customers-that-have-to-follow). Until then the legal texts count.
- **Two sentences of the page that is built** are not true for the hosted BidCad and change with their tasks: that DWG needs the server (`packages/workbench/src/engine/Notices.tsx`, P15.14), and that BidCad starts without a connection (`apps/web/src/pwa/PwaStatus.tsx`, P15.4 or P15.16).
- The sentences for empty, loading, no network and refused are written by the tasks that build the screens.
