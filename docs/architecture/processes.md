# Processes, step by step

State: 2026-12-25. Words as in the [glossary](glossary.md). The states that things go through are in [states.md](states.md).

**Built** today is only what works without a server: the first part of [4](#4-working-and-saving), opening a file ([5](#5-open-a-drawing)), most of [10](#10-render-or-export), and *Undo* ([17](#17-going-back-in-the-history)). Everything else is **designed** in [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md), with the task that builds it named in each section. Where something stands on a branch it says **in progress**.

| | Process | | Process |
|---|---|---|---|
| 1 | [Sign up](#1-sign-up) | 11 | [Buy](#11-buy) |
| 2 | [Log in](#2-log-in) | 12 | [Renew](#12-renew) |
| 3 | [Log in elsewhere](#3-log-in-elsewhere) | 13 | [A payment fails](#13-a-payment-fails) |
| 4 | [Working and saving](#4-working-and-saving) | 14 | [Stop the renewal](#14-stop-the-renewal) |
| 5 | [Open a drawing](#5-open-a-drawing) | 15 | [A seat goes to somebody else](#15-a-seat-goes-to-somebody-else) |
| 6 | [No network, and back](#6-no-network-and-back) | 16 | [A person leaves a company](#16-a-person-leaves-a-company) |
| 7 | [12 hours without activity](#7-12-hours-without-activity) | 17 | [Going back in the history](#17-going-back-in-the-history) |
| 8 | [An AI connects](#8-an-ai-connects) | 18 | [The same thing arrives twice](#18-the-same-thing-arrives-twice) |
| 9 | [An AI works in the open tab](#9-an-ai-works-in-the-open-tab) | 19 | [Our server restarts](#19-our-server-restarts) |
| 10 | [Render or export](#10-render-or-export) | 20 | [An account is deleted](#20-an-account-is-deleted) |

**Two rules hold in all of them.** A change in the database happens completely or not at all, so a power cut in the middle leaves the state from before. And each thing a person does carries a key, so a repeat does nothing new ([18](#18-the-same-thing-arrives-twice)).

---

## 1. Sign up

Designed: P15.3, P15.7 · [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts)

| | |
|---|---|
| **Who starts it** | Somebody without an account, or somebody a company has invited |
| **What they see** | A form, then "look into your mail", then the page to pay |
| **What is kept** | The account, its personal workspace, and which texts were accepted in which version |
| **If it breaks in the middle** | See below the steps |

```mermaid
sequenceDiagram
  actor P as Person
  participant B as Page
  participant S as Server program
  participant M as Mail service
  P->>B: name, mail, password, country, state
  B->>S: sign up
  S->>S: account, workspace and mail, all in one
  S-->>B: look into your mail
  S->>M: mail with a link
  P->>B: opens the link, presses the button
  B->>S: confirm
  S-->>B: confirmed
```

1. The person enters name, mail address, a password of at least 15 characters, and the country and state they live in. Only the United States are served for now. They tick that they are 18 or older and accept the terms. Another box, about being told of a leak by mail, is voluntary.
2. The server refuses passwords that are common, stolen or contain the own name. It asks a public list for the stolen ones and shows it only five characters of a hash.
3. It makes the account, its personal workspace and the mail in one step.
4. The answer on the screen is **the same for every address**, also when it has an account already. Only the mail says so. Nobody can find out who is a customer.
5. The link opens a page with a button. Only the button confirms, because some mail programs open links by themselves. The link works for 24 hours, once.
6. The browser in which it is pressed counts as a usual one from the start.
7. Until it is confirmed, the account can do one thing: ask for a new link. After 30 days without that it is deleted whole, and the address is free again.
8. After logging in there is nothing yet but the page to pay ([11](#11-buy)). There is no trial (R-62). Who was invited by a company accepts the invitation instead.

**If it breaks:** the page is closed after sending: the mail comes all the same. The link is too old: log in and ask for a new one. The mail service is away: the mail waits in the outbox and is tried again. Pressed twice: one account.

## 2. Log in

Designed: P15.3, P15.4 · [ADR-0009 §1](../adr/0009-web-accounts-sessions-and-ai.md#1-accounts), [§2.1](../adr/0009-web-accounts-sessions-and-ai.md#21-what-ties-a-session-to-one-computer)

| | |
|---|---|
| **Who starts it** | The person, with mail address and password. No code, no mail to wait for (R-83) |
| **What they see** | Their drawings, or the question of [3](#3-log-in-elsewhere) |
| **What is kept** | The session, with browser, system and time |
| **If it breaks in the middle** | They try again. If the session had begun already, BidCad may ask whether to close it |

```mermaid
flowchart TB
  start["Mail and password"] --> many{"Too many wrong tries<br/>from here?"}
  many -->|"yes"| stop["Not checked any more.<br/>Use the usual browser<br/>or: Forgot password"]
  many -->|"no"| right{"Right?"}
  right -->|"no"| same["Same answer, whatever<br/>of the two was wrong"]
  right -->|"yes"| live{"Open elsewhere?"}
  live -->|"no"| begin["The session begins"]
  live -->|"yes, but silent<br/>for 2 minutes"| old["The old one ends<br/>in the same moment"]
  old --> begin
  live -->|"yes"| ask["The question,<br/>see process 3"]
  begin --> new{"New browser?"}
  new -->|"yes"| tell["Mail, and a line<br/>at the usual place"]
  new -->|"no"| list["Their drawings"]
  tell --> list
```

1. The page makes a **place key** that never leaves this browser, and sends its public half along.
2. The server looks at the counters first. Wrong tries are counted for each known browser, for all unknown ones together, and for each network. When too many have come, it no longer checks passwords from there. **The account is never locked**, so a stranger who fails on purpose does not shut anybody out at their usual browser.
3. If the account is open elsewhere and that place answered within the last 2 minutes, the question of [3](#3-log-in-elsewhere) comes. If it was silent for longer, its session ends without a question: that place cannot be reached, and waiting for it would lock the person out. Its work is in its journal and comes back as a separate version. The person reads when it was last seen.
4. The session begins. The browser gets a cookie. The page then proves about every 4 minutes with its place key that it is still the same browser. A copied cookie alone opens nothing.
5. A **new browser** is let in, but the person gets a mail, and a line appears at the usual place with *It was not me*. In its first 24 hours it opens 30 drawings at full speed and then one a minute, and it cannot change password or mail address, buy more seats or change anything about people.
6. If the terms have changed and this person has to accept them, that comes before anything else. Until then they look and download ([ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions)).
7. After a leak of passwords everybody chooses a new one first: in a usual browser right after the old one, elsewhere by *Forgot password*.
8. If an AI was connected before, BidCad asks "Go on with it?" ([8](#8-an-ai-connects)).

## 3. Log in elsewhere

Designed: P15.4, P15.6 · [ADR-0009 §2.2](../adr/0009-web-accounts-sessions-and-ai.md#22-logging-in-when-the-account-is-open-elsewhere), [§2.3](../adr/0009-web-accounts-sessions-and-ai.md#23-how-a-session-ends)

| | |
|---|---|
| **Who starts it** | The person at another browser, also one on the same computer |
| **What they see** | At the new place: where BidCad is open, since when and when it was last seen, *Go on here* or *Cancel*. At the old one: that somebody logs in, and then that BidCad was closed here |
| **What is kept** | Everything that was drawn. A render under way goes on to its end |
| **If it breaks in the middle** | Before the confirmation nothing has changed. After it the old place is closed, whatever happens to the new one |

```mermaid
sequenceDiagram
  participant N as New place
  participant S as Server program
  participant O as Old place
  N->>S: mail and password
  S-->>N: open in another browser since 9.12, last seen 14.03
  S->>O: somebody is logging in
  O->>S: sends what is still waiting
  alt Cancel
    N->>S: cancel
    Note over N,O: nothing has changed
  else Go on here
    N->>S: go on here
    S->>S: old session ends, new one begins, in one step
    S-->>N: logged in
    S->>O: closed here
    O->>S: last records, within 5 seconds
    O->>S: one last upload, within 10 minutes
    O->>O: the drawing leaves the screen
  end
```

1. The new place gives the right password. Only then does it learn where the account is open.
2. The old place is told at once and sends what is still waiting.
3. *Cancel* changes nothing.
4. *Go on here* ends the old session and begins the new one in the same step of the database. There is never a moment with two.
5. The old place still has 5 seconds for its last records, and 10 minutes to finish one last upload. That upload becomes a separate version, so it cannot disturb what the new place draws.
6. The connection of an AI stops with the old session.
7. A render that runs at the old place goes on there, and its file is kept there. New ones do not begin.
8. When all is sent, the old place deletes what it had stored. If something could not be sent, it stays, sealed, and comes back at the next login there.

**If it breaks**

- *Two places press "Go on here" at the same moment:* the second is told what is open now and asked again. Nobody is thrown out by a click that meant somebody else.
- *The old place has no network:* it learns it at its next contact. What was drawn there meanwhile becomes a separate version ([6](#6-no-network-and-back)).
- *It was somebody else:* *It was not me* at the usual browser ends that session at once, keeps every younger browser out for 24 hours and leads to a new password.

## 4. Working and saving

| | |
|---|---|
| **Who starts it** | Every finished command, by hand or by an AI. Nobody has to press save (R-82) |
| **What the person sees** | "Saving", then "Saved" |
| **What is kept** | Every step |
| **If it breaks in the middle** | At most the command that was not finished is gone |

### Today: against crashes only

Built · [ADR-0005](../adr/0005-crash-containment.md), [protocol.md](../protocol.md#crash-containment-and-the-recovery-journal)

The page writes each finished command into the journal of this tab, and the whole drawing after 50 commands or 2 minutes. If the engine crashes, the page starts a new one, loads the last drawing and carries out the commands after it. After a closed tab BidCad offers the drawing at the next start. To keep a drawing, the person saves it as a DXF file on their computer.

This is not enough for the web, and it is said openly: the journal belongs to the tab and not to a person, it is not locked, and nobody is told when the browser's storage is full.

### A step is saved

Designed: P15.5b, P15.5c. The record itself is in progress: P15.5a · [ADR-0009 §3.1 to §3.3](../adr/0009-web-accounts-sessions-and-ai.md#3-no-lost-work)

```mermaid
sequenceDiagram
  participant P as Page
  participant J as Journal
  participant S as Server program
  participant D as Database
  P->>J: record of the step, sealed
  Note over P: Saving
  P->>S: some records together, after 1 second at most
  S->>D: write them, if this tab has the pen<br/>and they follow the last one
  alt in order
    D-->>S: on the disk
    S-->>P: saved
    Note over P: Saved
    P->>J: these can go
  else too late, or somebody wrote in between
    D-->>S: refused
    P->>S: the result as a separate version
  end
```

1. A command is finished. The engine says what is different in the drawing now. That is the **record**: a result, not the command.
2. The page writes it into the journal first. From here on a crash loses nothing.
3. At most a second later it goes to the server, together with others.
4. The server looks at the first part of each record only: right drawing, next number, follows the last one. The database looks whether this tab has the **pen**. The server never looks into the record.
5. When it is on the disk, the page says "Saved" and removes it from the journal.
6. The pen comes by itself to the tab in which somebody draws. Any number of drawings can be open. If two people meet in one drawing, the second one sees who works there and looks on.

### What New, Save and Save as mean then

Designed: P15.5b, P15.5c, P15.7 · [ADR-0009 §3.2](../adr/0009-web-accounts-sessions-and-ai.md#32-what-is-saved-when-and-where)

| Word | What it does |
|---|---|
| **New** | Makes a drawing on the server at once |
| **Add a file** | The browser reads a file from the computer and makes a drawing of it |
| **Save** | Sends what still waits. With a name it also keeps the state of now as a version with that name, for as long as the drawing |
| **Save as** | A second drawing with the state of now. The history stays with the first |
| **"Save changes?"** | Comes only while something could not be sent |

### Versions, so that the way back stays short

Designed: P15.5b, P15.5c. How large they become is measured in P15.23a, in progress · [ADR-0009 §3.2](../adr/0009-web-accounts-sessions-and-ai.md#32-what-is-saved-when-and-where), [§3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good)

From time to time the browser sends the whole drawing instead of a step:

| When | Kind | How long it stays |
|---|---|---|
| Every 200th step | mark | As long as the drawing |
| Before the first change by an AI | before the AI | As long as the drawing |
| Work that came too late | separate | As long as the drawing |
| *Save* with a name | with a name | As long as the drawing |
| Closing a drawing, logging out, 4 MiB of records since the last one | in between | Until its step is no longer among the last 1,000 |
| A step too large for a record, or one that brought a file along | in between | The same |

```mermaid
flowchart TB
  pack["The browser packs it,<br/>unpacks it once and compares"] --> begin["Start<br/>may this tab write here?"]
  begin --> parts["The parts<br/>each can be sent again"]
  parts --> finish{"End<br/>who has the pen now?"}
  finish -->|"this tab still"| next["The next version"]
  finish -->|"not any more"| separate["A separate version"]
  finish -->|"too late, or ended<br/>for safety"| refused["Refused,<br/>the bytes are deleted"]
```

An upload is allowed at its start and **judged at its end**. So a slow line cannot change what somebody else has drawn since. It counts only when the file is really on the disk.

### If it breaks in the middle

| What | What happens |
|---|---|
| The engine crashes | The page starts a new one and opens the journal. One finds the drawing as it was |
| The tab or the computer goes off | The rest is in the journal and goes up at the next login in this browser |
| In the middle of a command | It is ended as *Enter* would, if that is allowed there, otherwise it is dropped. What was confirmed stays |
| The storage of the browser is full | A visible warning. Records are sent without waiting |
| The server is away | "Saving" takes longer. Drawing goes on ([6](#6-no-network-and-back)) |
| Our disk gets full | We are told at 60 %. Above 80 % those who sent least go first. In the last 10 % the one account waits that filled most of the rest; its work stays in its browser. Everybody else saves on |

## 5. Open a drawing

Designed: P15.5d. Opening a file from the computer is built · [ADR-0009 §3.7](../adr/0009-web-accounts-sessions-and-ai.md#37-opening-a-drawing)

| | |
|---|---|
| **Who starts it** | The holder, or the owner of the company |
| **What they see** | The drawing. With a right to look only, the tools for changing are not there, and a line says why. Downloading as DXF works for everybody who can open it |
| **What is kept** | Nothing changes by opening |
| **If it breaks in the middle** | The last good state opens, with one line that says so |

```mermaid
flowchart TB
  ask["Which version,<br/>which records after it?"] --> alone["A worker of its own loads them<br/>at most three files, and up to 199 steps"]
  alone --> good{"Does it open, and is it<br/>the drawing that was saved?"}
  good -->|"yes"| show["The engine takes it over,<br/>the worker ends"]
  good -->|"no"| last["The last good state opens.<br/>The records are kept, we are told"]
```

1. The server gives out a version and the records after it, as stored bytes.
2. A worker that has nothing else puts them together. A drawing made by somebody else is treated like a file from a stranger: nothing in it is carried out, and everything is checked.
3. The digest shows whether it is really the drawing that was saved.
4. If it is not, or if the worker breaks down, the last good state opens. The person reads from what time it is. To go on from there, a whole version is saved first.

## 6. No network, and back

Designed: P15.5c · [ADR-0009 §3.4](../adr/0009-web-accounts-sessions-and-ai.md#34-work-that-comes-back-late)

| | |
|---|---|
| **Who starts it** | The network goes away, or our server does |
| **What the person sees** | "Saving" that lasts. After 12 hours: "Connect to the internet to go on. Your work is kept." |
| **What is kept** | Everything, sealed in the browser |
| **If it breaks in the middle** | The journal is still there at the next start with network |

```mermaid
flowchart TB
  gone["No network"] --> draw["Drawing goes on,<br/>steps wait in the journal"]
  draw --> long{"12 hours without<br/>any contact?"}
  long -->|"yes"| look["Only looking,<br/>nothing is lost"]
  long -->|"no"| back["Network is back"]
  look --> back
  back --> may{"Logged in here, and<br/>may they still edit it?"}
  may -->|"no"| wait["Nothing is sent.<br/>It stays sealed"]
  may -->|"yes"| same{"Same session, and nobody<br/>wrote meanwhile?"}
  same -->|"yes"| on["It goes on top,<br/>as if nothing had happened"]
  same -->|"no"| apart["It becomes<br/>a separate version"]
```

1. The open tab goes on drawing. A render does not notice anything.
2. After 12 hours without contact it only shows the drawing.
3. When the network is back, the page asks three things: is the account logged in here, may it still edit this drawing, and is everything as it was left?
4. If so, the steps are added. If somebody used the account elsewhere meanwhile, or the owner of the company has drawn in it, the work becomes a **separate version**. A notice offers *Open* and *Use this one*. Using it adds a new step on top and deletes nothing.

Two things to know. The server counts the 12 hours without activity from the last touch it heard of, so the session can end earlier than the tab stops drawing. Then the work comes back as a separate version, not on top. And BidCad cannot be **started** without network in the first version.

## 7. 12 hours without activity

Designed: P15.4 · [ADR-0009 §2.4](../adr/0009-web-accounts-sessions-and-ai.md#24-presence-and-12-hours-without-activity)

| | |
|---|---|
| **Who starts it** | Nobody: 12 hours have gone by |
| **What the person sees** | "BidCad was closed after 12 hours without use. Everything is saved." and *Log in* |
| **What is kept** | Everything, also what nobody saved by hand (R-82) |
| **If it breaks in the middle** | If the page is gone, the server ends the session alone. What was not sent waits in the journal |

```mermaid
flowchart TB
  touch["Last touch of the person"] --> hours{"12 hours<br/>without activity?"}
  hours -->|"no"| open["The session goes on"]
  hours -->|"yes"| there{"Is the page<br/>still there?"}
  there -->|"yes"| send["It sends everything, makes<br/>a version and logs out"]
  there -->|"no"| alone["The server ends<br/>the session by itself"]
```

| Counts as activity | Does not count |
|---|---|
| Mouse, keyboard or touch, in any tab | An open tab |
| A render, video or export that gets on, if it began within 12 hours after the last touch, whoever started it | Calls of an AI |
| | A job that hangs, or one that began later |

A job that does not count keeps nothing open, but one that is under way at the end **is finished**, and its file is kept. Somebody who starts a long film in the evening finds it in the morning.

## 8. An AI connects

Designed: P15.8 · [ADR-0009 §5.1](../adr/0009-web-accounts-sessions-and-ai.md#51-what-the-person-does-and-reads) to §5.3 (with all texts of the screens)

| | |
|---|---|
| **Who starts it** | The person, in their own AI |
| **What they see** | Four steps: copy an address, paste it in the AI, log in, allow. No technical word (R-72), except in the address itself and under *Show me how* |
| **What is kept** | That this AI may work for this account, until it is ended or not used for 30 days |
| **If it breaks in the middle** | Nothing is connected. They begin again in their AI |

```mermaid
sequenceDiagram
  actor P as Person
  participant A as AI program
  participant S as Server program
  participant Q as Page with the question
  P->>A: pastes the address
  A->>S: may I?
  S-->>A: ask the person here
  A->>Q: opens the page
  Q-->>P: Allow this AI to work on your drawing?
  P->>Q: Allow
  Q->>S: allowed, signed with the place key
  S-->>A: a code, for 60 seconds and one use
  A->>S: the code
  S-->>A: a permission for 10 minutes, and one to renew it
```

1. The person copies an address under *Your AI* and adds it in their AI.
2. The AI asks our server and is sent to a page of BidCad. Whoever is not logged in logs in first.
3. The page says what the AI can and cannot do (see and draw in the open drawing, and make renders, videos and exports of it on this computer), that what it reads **goes to the company of that AI**, and from which address the question comes. It warns when something does not fit, for example when the person did not start this in BidCad.
4. *Allow* works from one second after the page is in front, so a click meant for another page does not hit it.
5. The AI is connected. A strip above the drawing says so, with *End*.

**There are two locks.** *Allow* is the first, once. The second is one click in **every new session**: "Go on with this AI?" So a stolen permission opens nothing while the person is not there, and the AI stops when the session ends (R-69).

**One AI at a time.** If another one asks, the person chooses which stays. If somebody shows a permission that was already renewed, there are two copies: the connection ends, and the person is told.

## 9. An AI works in the open tab

Designed: P15.8, P15.9b. The list of what is allowed is built (P15.9a) · [ADR-0009 §5.5 to §5.7](../adr/0009-web-accounts-sessions-and-ai.md#55-one-call-and-no-rate-limit)

| | |
|---|---|
| **Who starts it** | The AI, because the person asked it for something |
| **What the person sees** | The drawing changing, "… is drawing" and *Stop* |
| **What is kept** | The state before the AI began, and each call as one step |
| **If it breaks in the middle** | The step is taken back completely. If the answer was lost, the AI is told that it may have happened |

```mermaid
sequenceDiagram
  participant A as AI program
  participant S as Server program
  participant T as Open tab
  A->>S: a call, such as draw these walls
  S->>S: permission, go on, right, on the list?
  S->>T: passes it on
  T->>T: on the list? nobody busy?
  opt first change in this drawing
    T->>S: version before the AI
    S-->>T: on the disk
  end
  T->>T: carries it out as one step
  T-->>S: result
  S-->>A: result, and whether it is saved
```

1. The server checks permission, session and right **at every call**, and whether the tool is on the list. It passes the call to the tab marked "the AI works here". It understands nothing of it.
2. The tab checks the list again. If the person is in the middle of a command, the call waits for up to 10 seconds.
3. Before the first change the drawing is kept as it was. The change waits until that is on the disk.
4. The engine carries it out in front of the person's eyes. However large it is, it is **one step** and one undo.
5. The next call of this account runs after this one. There is no other limit, not for each minute and not for each day (R-87).

| What can be in the way | What the AI is told | Has anything happened? |
|---|---|---|
| BidCad is closed, or the tab sleeps | Please open BidCad, then ask me again | No |
| Another drawing is in front | Go back, or choose that one | No |
| The person is in the middle of something | Finish it, then ask me again | No |
| The subscription is not paid, or there is no seat | Why, in one sentence | No |
| It took too long, or the AI itself broke off | That it was stopped | No, it was taken back |
| The line broke after the tab had begun | Look at the drawing first | Perhaps. It is never sent twice |

**What an AI can reach at most:** the one drawing that is open. No other drawing, no list, no file, no address, no setting. A text in the drawing may deceive it, and nobody can prevent that; this is why its reach is so small and the state before it is kept.

## 10. Render or export

Built: by hand, for pictures, videos and files. Designed: the lock on finished files (P15.5c), and starting them by an AI in the tab (P15.9b) · [ADR-0007](../adr/0007-3d-engine.md), [ADR-0008](../adr/0008-gpu-path-tracer.md), [ADR-0009 §2.3](../adr/0009-web-accounts-sessions-and-ai.md#23-how-a-session-ends)

**Everything happens on the computer of the person. Our server does nothing (R-90).**

| | |
|---|---|
| **Who starts it** | The person, or their AI |
| **What the person sees** | How far it is, a picture that gets better, *Stop* |
| **What is kept** | Cameras, light and settings in the drawing, so it can be made again anywhere. The file itself on the computer |
| **If it breaks in the middle** | The drawing is untouched. The picture is made again |

```mermaid
flowchart TB
  subgraph computer["Computer of the person"]
    start["Render, video or export"] --> kind{"What is made?"}
    kind -->|"picture"| scene["The engine hands over<br/>the 3D scene, once"]
    kind -->|"video"| scene
    kind -->|"PDF, DXF, SVG, PNG"| copy["The engine hands over<br/>a copy of the drawing"]
    scene --> card{"Can the graphics<br/>card do it?"}
    card -->|"yes"| fast["Card worker"]
    card -->|"no"| slow["Render workers<br/>on the processor"]
    fast --> file["Finished file"]
    slow --> file
    copy --> export["Export worker"]
    export --> file
    file --> save["The person saves it"]
  end
```

1. The engine hands over a copy. From then on the person can go on drawing.
2. A picture is made on the graphics card if there is one that can do it, otherwise on the processor. If the card fails half way, the processor takes over, and the page says why.
3. A video is made picture by picture, and the video worker puts them together. A video of the simple 3D view is drawn by that worker itself.
4. A PDF, DXF, SVG or PNG of the plan is made by the export worker, a second copy of the engine.
5. The person saves the file, or chooses a place for a video beforehand and it is written there while it is made.

**What was chosen is what comes out (R-94).** Two cases do not keep to that yet: a picture too large for the memory is refused, and paper in best quality is made with fewer points. Both are being corrected (P15.24, in progress).

| If in the middle | Then |
|---|---|
| *Stop* | Nothing is left behind |
| The tab is closed | The picture is gone. It can be made again from the drawing |
| Another place takes over | It is finished here, and the file stays here |
| The right ends (seat taken back, left the company) | It is stopped, the unfinished file is deleted |
| The subscription ends | The one under way is finished, no other begins |

The last three are designed. So is this: finished files wait sealed in the browser until they are saved, also after logging out.

## 11. Buy

Designed: P15.11 · [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions), [§8.2](../adr/0009-web-accounts-sessions-and-ai.md#82-nothing-happens-twice-r-88) · the words on the screen: [before-paying.md](../legal/before-paying.md)

| | |
|---|---|
| **Who starts it** | The person for themselves, or the owner of a company |
| **What they see** | Price, tax and total before the button; that it renews by itself; that there are no refunds; then the page of the payment provider |
| **What is kept** | The order, and which text was accepted |
| **If it breaks in the middle** | Who has paid gets what they paid, also when our server was away at that moment |

```mermaid
sequenceDiagram
  actor P as Person
  participant S as Server program
  participant V as Payment provider
  P->>S: period, seats, state
  S-->>P: price, tax, total and the text
  P->>S: Pay
  S->>S: writes the order, open for one hour
  S->>V: a page to pay this order
  P->>V: pays
  V->>S: message, something has changed
  S->>V: what is true?
  V-->>S: this order is paid
  S->>S: gives seats and period, once
  S-->>P: BidCad opens, and a mail as proof
```

1. The person chooses month, quarter or year, and a company how many seats. The browser never sends an amount. The server makes it from the one list of prices (R-71).
2. Two boxes have to be ticked, one of them only about the renewal.
3. The server writes the **order first** and then asks the provider for a page to pay it. We never see a card number.
4. That it is paid can reach us in three ways: the message of the provider, the person who comes back, and our own question every 5 minutes. All three end in the same place, and it acts once.
5. The seats exist from then on. A mail says what was agreed.
6. When the hour is over and nobody has paid, the provider closes its page, and the order is *expired*. The person can simply begin again.

A seat bought in the middle of a period costs the days that are left. **Buying more** asks for the password again and for a usual browser, because it charges what the provider has stored. **The first purchase, and beginning again after paying stopped, ask for neither:** they lead to the page of the provider, where the person says how they pay.

If somebody begins again with fewer seats than there are people with one, the page asks who keeps a seat. The others lose theirs in the step that gives the period.

**If it breaks:** pressed twice, or two pages open: one order, one charge. Once paid, an order is never open again. Paid just as the hour ended, and we learn of it later: we ask the provider, and the order counts if nothing has taken its place; otherwise all of the money goes back. A payment too many goes back too, once, and we are told. No money stays with us without anything for it. Once a day all payments are compared with all orders.

## 12. Renew

Designed: P15.11 · [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions) · times and words: [before-paying.md](../legal/before-paying.md), [N3 to N6](../legal/README.md#3-what-the-program-must-do-because-of-the-law)

| | |
|---|---|
| **Who starts it** | Nobody: the period ends |
| **What the person sees** | Mails before it, and one after it with the amount |
| **What is kept** | One order for each period, and that the reminders went out |
| **If it breaks in the middle** | Not charged: [13](#13-a-payment-fails). Charged twice: the second goes back |

```mermaid
flowchart TB
  remind["Reminders by mail"] --> order["We make the order<br/>for the next period"]
  order --> stopped{"Was the renewal stopped<br/>until the last day?"}
  stopped -->|"yes"| end1["No charge.<br/>Open and download only"]
  stopped -->|"no"| charge["The last day is over,<br/>the provider charges"]
  charge --> ok{"Did it work?"}
  ok -->|"yes"| next["The next period begins,<br/>a mail with the amount"]
  ok -->|"no"| fail["See process 13"]
```

1. **Reminders:** 35 and 10 days before a year ends, 10 days before a quarter ends, and once a year for everybody. Each has a link to stop. If the first one of a year is not out in time, we get an alarm, because the renewal may then not count.
2. We make the order for the next period before this one ends. There is one for each period, so it cannot be charged twice. Seats that are bought or given up meanwhile change this order.
3. The charge comes only after the last day has ended.
4. A seat that the owner gave up ends here. Until then they can take that back. A new price counts from here, never in the middle; a mail says so 25 days before.

**If it breaks:** stopped in time and charged all the same: the money goes back. Our server was away: it asks the provider later.

## 13. A payment fails

Designed: P15.11 · [ADR-0009 §7](../adr/0009-web-accounts-sessions-and-ai.md#7-subscriptions)

| | |
|---|---|
| **Who starts it** | The provider could not charge |
| **What the person sees** | Who pays gets a mail and a notice, both with *Pay now*. For 7 days everything works |
| **What is kept** | All drawings. There is no date on which they are deleted |
| **If it breaks in the middle** | A work under way is saved before the right to edit ends |

```mermaid
flowchart TB
  fail["The charge failed"] --> week["7 days in which<br/>everything works"]
  week --> paid{"Paid within them?"}
  paid -->|"yes"| all["As before"]
  paid -->|"no"| only["Open and download,<br/>nothing else"]
  only -->|"paid later"| all
  dispute["The bank takes<br/>a payment back"] -->|"at once"| only
```

1. The 7 days begin with the **first** failure. A new try of the provider does not start them again.
2. After them the pens are closed with 5 seconds for the last records. The session stays: the person sees their drawings and can download them as DXF (R-81). A render under way is finished.
3. *Pay now* on *Account*, *Subscription* opens the page of the provider for the order that failed. Paying brings everything back.
4. If somebody asks their bank to take a payment back, the 7 days do not apply.

In a company the owner then sees and downloads all drawings, everybody else with a seat their own. The seats stay where they are. Memberships can end, but nobody is invited, no seat or role changes, and no drawing is passed on until it is paid again.

## 14. Stop the renewal

Designed: P15.11 · [ADR-0009 §4.4](../adr/0009-web-accounts-sessions-and-ai.md#44-one-source-of-permissions-r-78) · words: [before-paying.md, part 4](../legal/before-paying.md#4-stopping-the-renewal)

| | |
|---|---|
| **Who starts it** | Who pays: *Account*, *Subscription*, *Stop renewal* |
| **What they see** | What happens then, one button, and a mail as proof. No password again, no reason, no offers |
| **What is kept** | Everything works to the end of what was paid. The drawings stay after it |
| **If it breaks in the middle** | Our own note counts, at once. The provider is told again until it answers. If it charges all the same, all of it goes back |

```mermaid
sequenceDiagram
  actor P as Person
  participant S as Server program
  participant V as Payment provider
  P->>S: Stop renewal
  S->>S: noted, mail written
  S-->>P: done, you will not be charged again
  S->>V: do not renew this one, again until it answers
  Note over P,S: everything works until the last day
  opt before the last day ends
    P->>S: Renew again
    S->>V: renew it after all
  end
  S->>S: last day over, open and download only
```

Stopping gives no money back (R-75). It can be taken back until the period ends.

## 15. A seat goes to somebody else

Designed: P15.10 · [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies)

| | |
|---|---|
| **Who starts it** | The owner, or an administrator. An administrator cannot touch the owner's seat or that of another administrator |
| **What the people see** | The one: BidCad was closed here. The other: a mail with an invitation, or BidCad opens |
| **What is kept** | All work and all drawings. **The drawings do not go along with the seat** |
| **If it breaks in the middle** | The seat is with the one or with nobody. Never with both |

```mermaid
flowchart TB
  back["The seat is taken back"] --> out["That person is logged out,<br/>their work is saved"]
  out --> free["The seat is free"]
  free --> who{"Who gets it?"}
  who -->|"the same person"| give["It is theirs at once"]
  who -->|"the owner"| give
  who -->|"somebody else"| days{"30 days since it last<br/>went to a new person?"}
  days -->|"no"| wait["It waits"]
  days -->|"yes"| known{"In the company<br/>already?"}
  known -->|"yes"| give
  known -->|"no"| mail["Invitation, 7 days"]
  mail -->|"accepted"| give
```

1. Taking back works at once. The session of that person ends as in a take-over, with 5 seconds and one last upload.
2. A seat goes to a **different** person at most once in 30 days, counted from the last acceptance. The owner may always take one for themselves. The database keeps this rule too (designed, P15.10).
3. Who has no account yet gets a link that is tied to their mail address. An invitation that nobody accepts does not count, and it dies when the one who wrote it leaves.
4. Without a seat a person sees only the frame of the page: the name of the company, and whom to ask: the owner, by name. No drawing, not even the name of one (R-80).
5. The drawings stay where they are: with the company, and with this person as their holder. With a new seat they find them again. The owner sees them all the time and can pass them on to somebody else.

## 16. A person leaves a company

Designed: P15.10 · [ADR-0009 §6](../adr/0009-web-accounts-sessions-and-ai.md#6-companies), [§9.1](../adr/0009-web-accounts-sessions-and-ai.md#91-the-three-cases-that-matter-most)

| | |
|---|---|
| **Who starts it** | The owner, or an administrator. Or the person themselves |
| **What they see** | One page with two questions: who gets the seat, who gets the drawings |
| **What is kept** | All drawings and their whole history, in the company (R-70). The person keeps their own personal workspace |
| **If it breaks in the middle** | One step of the database: all of it or nothing |

```mermaid
sequenceDiagram
  actor O as Owner
  participant S as Server program
  participant L as Tab of who leaves
  participant R as Who gets the drawings
  O->>S: leaves, seat to A, drawings to B
  S->>S: membership, seat, session, AI and pen end
  S->>L: BidCad was closed here
  L->>S: last records, within 5 seconds
  L->>L: drawings and their key leave the browser
  S->>S: makes the newest version whole
  S->>R: these drawings are yours now
```

1. The owner answers both questions, and everything happens in one step (R-85). The password is asked for, and a usual browser.
2. The person is out in that moment, also when they were in their own workspace. Their AI stops. Invitations they wrote are void.
3. What they had confirmed is in the drawing. One upload that had begun becomes a separate version for the owner.
4. Their browser deletes what it had stored of this company, finished files too. If the computer is off, that happens at its next contact. Work done there without network is no longer accepted.
5. **The receiver** sees each drawing as it is now and everything from then on. The past stays with the owner, who can open it to them. Until the newest version was put together they read "This drawing is being prepared".

**When an administrator does it,** the drawings are not given on. They wait for the owner, who finds a line about it and decides. So nobody reaches the drawings of a colleague by a detour.

**When the person leaves by themselves,** it is the same step without the two questions: the seat is free, the drawings stay with the company and wait for the owner. It asks for the password and a usual browser. The owner cannot leave: they close the company, or we pass it on. After paying stopped, too, the two questions are not asked.

*What cannot be taken back:* what the person had downloaded before.

## 17. Going back in the history

Designed: P15.5b, P15.7 · [ADR-0009 §3.6](../adr/0009-web-accounts-sessions-and-ai.md#36-the-history-the-last-1000-steps-one-by-one-before-them-every-200th-for-good). *Undo* in the open drawing is built

| | |
|---|---|
| **Who starts it** | Who may see the drawing. Using an old state needs the right to edit |
| **What they see** | A list with time, person or AI, and command. Arrows to go through it |
| **What is kept** | Everything. Going back deletes nothing |
| **If it breaks in the middle** | The drawing is as it was. Looking changes nothing |

```mermaid
flowchart TB
  list["The list of steps"] --> which{"Among the last<br/>1,000 steps?"}
  which -->|"yes"| step["Every single one<br/>can be shown"]
  which -->|"no"| mark["Every 200th<br/>can be shown"]
  step --> look["The old state on the screen"]
  mark --> look
  look -->|"back to today"| list
  look -->|"Use this one"| top["A new step on top,<br/>with the old state"]
```

1. *Undo* works as always in the open drawing. When a drawing was opened again and *Undo* has nothing left, the same key opens the history.
2. The last 1,000 steps are there one by one, across days and computers. Before them there is a state every 200 steps, for as long as the drawing exists.
3. *Use this one* makes an ordinary new step. So one can go back from going back.
4. A version that somebody gave a name stands in the list with it and stays for good. So does the state before an AI began, because a busy AI makes 1,000 steps quickly.

A receiver of a drawing sees its history only from the day it was passed on.

## 18. The same thing arrives twice

Designed: P15.2b (in progress), P15.22 · [ADR-0009 §8.2](../adr/0009-web-accounts-sessions-and-ai.md#82-nothing-happens-twice-r-88)

| | |
|---|---|
| **Who starts it** | A double click, a page that was loaded again, a lost answer, a provider that repeats |
| **What the person sees** | The same answer as the first time |
| **What is kept** | One effect |
| **If it breaks in the middle** | The first one failed: nothing was stored, and the second does it. The first one worked: the second gets its answer |

```mermaid
sequenceDiagram
  participant B as Page
  participant S as Server program
  participant D as Database
  B->>S: Pay, key 7
  B->>S: Pay, key 7, a second click
  S->>D: note key 7 and make the order, in one step
  D-->>S: done
  S-->>B: order made
  S->>D: note key 7
  D-->>S: there already, with this answer
  S-->>B: order made, the same one
```

1. The key is made when the **question appears**, not when the button is pressed. So two clicks have the same one.
2. Key, effect and answer are stored in one step. There is no "being worked on" that could be left over after a crash.
3. If both arrive at the same moment, the database lets the second wait for the first.
4. The same key with another content is a mistake of the program: it is refused and changes nothing.

| What | How a repeat is recognised |
|---|---|
| Buying, creating, deleting, inviting, leaving, passing on | The key of the action |
| A renewal | Workspace and period |
| A message of the provider | Its number |
| A payment that goes back | The number of the payment |
| Records of a drawing | The journal and the place in it |
| A part of an upload | The same part is the same part |
| A call of an AI | Its number, which the tab writes down with the record |
| A mail | Written together with its cause, sent by its number. Two only if the mail service took one and did not say so |

## 19. Our server restarts

Designed: P15.2b, P15.19 · [ADR-0009 §8.6](../adr/0009-web-accounts-sessions-and-ai.md#86-bidcads-share-of-the-machine), [ADR-0011 §4.2](../adr/0011-hosting.md#42-the-way-of-a-new-version) (proposed)

| | |
|---|---|
| **Who starts it** | We, for a new build. Or a fault |
| **What the person sees** | "Saving" that takes longer. Who logs in at that moment: "BidCad is starting, one moment" |
| **What is kept** | Sessions, pens, orders and drawings are in the database |
| **If it breaks in the middle** | The old build starts again |

```mermaid
sequenceDiagram
  participant T as Open tab
  participant O as Old build
  participant N as New build
  O-->>T: restarting
  O->>O: 30 seconds to finish what is under way
  T->>T: draws on, steps wait in the journal
  O->>N: ends, the new one starts
  T->>N: connects again, after a random time
  T->>N: sends what waited
  N-->>T: saved
```

1. Before that, the new build was tried beside the old one, without work, so a wrong setting is found while everybody still works.
2. The old one tells the tabs and has 30 seconds for what is under way. Then the new one starts. There is a short gap, because only one runs at a time.
3. Each tab waits a random time before it connects again, so that not all come at once.
4. **No page loads itself again.** It says that a new version is ready, and the person decides. An older page goes on working.
5. If something is wrong, the old build starts again. It fits, because a delivery only adds to the database. What is no longer needed goes two deliveries later at the earliest.

| What was under way | What becomes of it |
|---|---|
| Drawing, a render, a video | Nothing. It runs in the browser |
| Saving | Goes up afterwards |
| An upload | The part that was cut off is sent again |
| A call of an AI | Has 30 seconds. After that the AI is told that it may have happened |
| Logging in, paying | The page tries again with the same key |

**A fault without notice** is the same without the 30 seconds. For the first 2 minutes afterwards every session counts as present, so that a login still asks before it closes another place.

**The machine itself is down:** nobody can log in, and open tabs draw on for up to 12 hours. **The disk is dead:** everything on it is lost, because there is no copy outside (R-95). The daily copy of the database lies on the same disk; it helps against a mistake of ours and not against this.

## 20. An account is deleted

Designed: P15.20b, the company P15.10 · [ADR-0009 §6.1](../adr/0009-web-accounts-sessions-and-ai.md#61-leaving-by-oneself-closing-a-company-deleting-an-account) · what we promise: [privacy text §7](../legal/privacy.md#7-deleting-your-account)

| | |
|---|---|
| **Who starts it** | The person, under *Account*, *Delete my account*. The owner closes a company in the same way |
| **What they see** | The question twice, and before it the offer to download. Then they are logged out, and a mail says that it is done |
| **What is kept** | Orders and agreed texts for the times of the law. Drawings of a company, with the name at the steps. Nothing else |
| **If it breaks in the middle** | The next run finds what is still there and goes on |

```mermaid
flowchart TB
  begin["Delete my account,<br/>asked twice"] --> leave["Leaves every company,<br/>session and AI end"]
  leave --> empty["Within the hour: mail, password,<br/>name and places are gone"]
  empty --> wait["30 days: drawings are still<br/>on our disk, seen by nobody"]
  wait --> rows["Steps and versions go"]
  rows --> bytes["Files go from the disk,<br/>then their rows"]
  bytes --> rest["The workspace goes.<br/>A number stays while an order<br/>or a company names it"]
```

1. The page asks for the password and a usual browser. The owner of a company is told to close it first.
2. In one step the person leaves every company, as in [16](#16-a-person-leaves-a-company), the renewal stops, and nobody can log in to this account any more. **It cannot be taken back.** What was paid is not given back.
3. A background job then empties the account. The address is free again.
4. The drawings of the own workspace wait for 30 days, because there is no copy if the mistake was ours. Then steps, versions and files are really deleted. Everything is gone within 60 days.
5. In a company the drawings stay, and so does the name at the steps the person made there. The job writes it into the ended membership before it empties the account.
6. What the law wants kept stays with a number and without the mail address, and goes when its time is over. The number goes last.

**Why a crash does no harm:** each piece is one step of the database and looks only at what is still there. A file goes from the disk before the row that names it. So a run that was cut off is simply done again, and no file is left that nobody knows.

**Who can delete:** only one function of the database, and it is not told whom. It finds by itself what was closed and when. An account that was never confirmed goes the same way, whole, after 30 days.
