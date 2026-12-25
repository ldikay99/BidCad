# Operation: run it, deliver it, see that something is wrong, act

State: 2026-12-25. Words as in the [glossary](glossary.md). Why it is built this way: [ADR-0011](../adr/0011-hosting.md) (**proposed**, it waits for the answers of its §0) and [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md).

**Read this first: almost everything here is designed, not built.** There is no BidCad on the server: no server program that serves, no delivery script, no watcher, no alarm, no test system. Do not try these steps on the machine yet. The words are those of the [README](README.md):

| Word | It means here |
|---|---|
| **Built** | In `main`, and it works |
| **In progress** | On a branch, not in `main`. It can still change |
| **Designed** | Decided on paper |

Where a step is a command that is already decided, the command stands here. Where it is not, the text says which task writes the script.

| You want to | Go to |
|---|---|
| Know what runs where, or start it | [1](#1-where-everything-runs) |
| Deliver a new build, or go back | [2](#2-deliver-a-new-build) |
| Understand an alarm | [3](#3-every-day) |
| Act on a fault | [4](#4-faults) |
| Handle a secret | [5](#5-secrets) |
| Data got out | [6](#6-when-data-got-out) |
| See what to make larger | [7](#7-growing) |
| See what is still open | [8](#8-what-is-still-open) |

## 1. Where everything runs

Designed: P15.19 · [ADR-0011 §1](../adr/0011-hosting.md#1-what-stands-where)

One machine of the company. BidCad shares it with other products. All work in 2D and 3D runs on the computer of the person, never here (R-90).

```mermaid
flowchart TB
  people["Browsers and AI programs"]
  outside["Alarm services outside"]
  services["Mail service and<br/>payment provider"]
  subgraph machine["Machine of the company"]
    proxy["Proxy, for all products"]
    program["Server program"]
    db[("Database")]
    files[("Disks of BidCad")]
    watcher["Watcher"]
    test["Test system"]
  end
  people -->|"https"| proxy
  proxy --> program
  proxy -.-> test
  program --> db
  db --> files
  program --> files
  program -->|"mails, orders"| services
  services -->|"payment messages"| proxy
  watcher -->|"looks at"| program
  watcher -->|"looks at"| files
  watcher -->|"fine, or not fine"| outside
  outside -->|"looks in"| proxy
```

In words: people and AI programs reach only the proxy. The proxy passes on to the server program and to the test system. The program uses the database and the disk of the files, and talks to the mail service and the payment provider. The database has a disk of its own. The watcher looks at the program and the disks and reports to alarm services outside. One of these also looks in from outside, through the proxy.

### The parts and their share

The share is what the system lets BidCad use ([ADR-0011 §3](../adr/0011-hosting.md#3-the-share-and-what-enforces-it), [ADR-0009 §8.6](../adr/0009-web-accounts-sessions-and-ai.md#86-bidcads-share-of-the-machine), [resources.md](resources.md#the-share-of-bidcad-on-the-server)). All of it is designed.

| Part | What it is for | Memory | Processor | Disk |
|---|---|---|---|---|
| **Server program** | Accounts, keeping drawings, passing calls of an AI, background jobs, the files of the page | 1 GB at most (works in 0.7) | 1 core | Its server log: 10 MB, 5 files, nothing older than 30 days. The files of the page lie in a folder of their own, size not fixed |
| **Database** (PostgreSQL 18) | Who, what and in which order | 2 GB at most | half a core | `db.img`, 10 GB. Its server log as above |
| **Files of drawings** | Versions, packed records, placed pictures | in the program | in the program | `files.img`, 30 GB. The daily copies of the database lie here too |
| **BidCad together** | | 3 GB, no swap | 1.5 of 4 cores | 40 GB, set aside from the first day |
| **Test system** | The same image, invented drawings | 1 GB | half a core | 5 GB, and a database of its own |
| **Watcher** | Looks every minute | outside the share, not given | not given | not given |
| **Proxy** | Certificate, limits, routes. **It belongs to all products** | 128 MB, of which 95 were in use; it needs more for BidCad ([server-baseline.md](server-baseline.md)) | not BidCad's | not BidCad's |

**The containers start again by themselves** after a crash and after a restart of the machine, but not when somebody stopped them by hand ([§3.1](../adr/0011-hosting.md#31-memory-and-processor)). So "stop BidCad" holds until somebody starts it.

The two disks are files of fixed size, each used as a disk. A full disk of a neighbour does not stop BidCad, and a full disk of BidCad does not stop the neighbours ([ADR-0011 §3.2](../adr/0011-hosting.md#32-disk-set-aside-not-only-counted)). What the machine has free was measured once: [server-baseline.md](server-baseline.md).

### What listens where

| Who listens | Where | Who can reach it |
|---|---|---|
| **Proxy** | Ports 80 and 443 | Everybody. **The only door.** Port 80 only sends on to https |
| **Server program** | Port 47320, on the network `bidcad-edge` | The proxy only. That network has these two members |
| **Server program**, figures and health | A second port, 47321, that the container hands to `127.0.0.1` of the machine and nowhere else | The machine itself, for the watcher. Numbers, no names |
| **Database** | Its usual port, on the network `bidcad-data` | The program only. **No port on the machine**, no way out |
| **Test system** | Through the proxy, under a name of its own | Everybody, because AI programs on the web connect from there. Sign-up is closed |

Outgoing, the program talks to the mail service, the payment provider, the public list of stolen passwords, and **the address where an AI program describes itself**. A stranger chooses that last address, so the program connects only to public ones, reads a small document and follows no redirect ([ADR-0009 §5.2](../adr/0009-web-accounts-sessions-and-ai.md#52-signing-in)). The firewall refuses new connections from `bidcad-edge` to private addresses and to the machine itself. **Whoever may command Docker on the machine sees everything**: no wall of BidCad holds against that ([ADR-0011 §3.3](../adr/0011-hosting.md#33-the-wall-towards-the-neighbours)). One container of the machine can today; that ends before the opening ([§2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first)).

### Start it

**On a developer's computer: built.** Everything listens on the computer itself only ([dev-setup.md](../dev-setup.md), [ADR-0006](../adr/0006-local-runtime-and-ports.md)).

```sh
bash scripts/dev.sh services up   # database and a catcher for mails
bash scripts/dev.sh web           # the page
bash scripts/dev.sh stop --with-services
```

`bash scripts/dev.sh server` builds the server program, which says that it has nothing to serve yet.

**On the machine, the first time: designed**, in this order.

| | Step | State and source |
|---|---|---|
| 1 | The open questions of [ADR-0011 §0](../adr/0011-hosting.md#0-what-needs-a-yes-first) are answered | Open, see [8](#8-what-is-still-open) |
| 2 | One visit to the proxy, agreed with whoever runs the other products: supported version, a network for BidCad, routes from a folder, and the socket of Docker out of reach | Designed, [§2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first) |
| 3 | The share and the two disks | Designed. The script of P15.19 does this |
| 4 | The secrets are made on the machine, one file each | Designed, [5](#5-secrets) |
| 5 | The database is prepared by its administrator: `setup/roles.sql`, then `setup/database.sql`, then the passwords of the roles | The files are built (`crates/server-core/setup/`) |
| 6 | `bidcad-server migrate` | In progress (P15.2b) |
| 7 | `bidcad-server prepare-files`, **once, by hand**. It takes only a new or empty folder and refuses one it does not know | The store does it (P15.5e, in progress); the command is designed, [§3.2](../adr/0011-hosting.md#32-disk-set-aside-not-only-counted) |
| 8 | `bidcad-server check`, then start, then `bidcad-server health` | In progress (P15.2b) |
| 9 | The route, then the trial round of [2](#2-deliver-a-new-build) | Designed. The script of P15.19 does this |

The test system comes first. Until BidCad opens, it is the only BidCad on the server ([§10](../adr/0011-hosting.md#10-the-test-system-s10)). Accounts are made there with `bidcad-server account create` (designed).

The server program refuses to start when something is wrong and says each thing in one sentence. It ends cleanly on the signal of the system: what is under way gets 30 seconds.

## 2. Deliver a new build

Designed: P15.19. The commands `check`, `migrate` and `health` are in progress (P15.2b) · [ADR-0011 §4](../adr/0011-hosting.md#4-delivery) · [process 19](processes.md#19-our-server-restarts)

**Who:** only the orchestrator. **When:** at the quietest hour that the figures of the watcher show. **Never while an alarm is open.** **How:** the script of P15.19 does the steps; it is described here so that you can check each one. The way of the image (step 2) waits for a yes, see [8](#8-what-is-still-open).

```mermaid
flowchart TB
  build["Build and test<br/>on the development computer"] --> trial["Test system first"]
  trial --> carry["Carry it to the machine,<br/>compare the sum"]
  carry --> check["The new program checks,<br/>the old one works on"]
  check --> migrate["Change the database,<br/>only adding"]
  migrate --> swap["End the old program,<br/>start the new one"]
  swap --> round{"Trial round<br/>all good?"}
  round -->|"yes"| done["Done"]
  round -->|"no"| back["Start the old image again,<br/>alarm"]
```

In words: build and test, try on the test system, carry it over and compare, let the new program check, change the database, swap, try it for real. If the trial round fails, the old build starts again.

| | Do | Check after it | If the check fails |
|---|---|---|---|
| 1 | Take a clean copy of the commit on `main` | The full gate in three browsers passed on it. `server_has_no_engine`, the checks for known holes | Do not deliver |
| 2 | Build the image on the development computer | The test of the image: one program and nothing else, not root, no fixed test session, does not start with missing settings. Its number was never used before. As soon as builds can be repeated exactly: a second one, made on another computer, has the same bytes. Today that cannot be counted on ([§4.1](../adr/0011-hosting.md#41-where-the-image-is-made-and-what-is-checked)) | Do not deliver |
| 3 | Put it on the **test system** | The trial round there | Do not deliver |
| 4 | Carry the image and its SHA-256 to the machine, with the key that can only deliver | The sum is right. There is room on the disk. No alarm is open | Stop. Carry it again |
| 5 | Lay the new files of the page **beside** the old ones | The old files are still there | Stop. Nothing has changed for anybody |
| 6 | `bidcad-server check` with the new program, beside the old one, without work | "Everything is ready.", and the list of planned changes of the database | Fix the setting it names. The old program works on |
| 7 | Only if the database changes: make a copy of it, in the way of [every day](#the-daily-copy-of-the-database) | The copy is complete and the rows of each table were written down | Stop |
| 8 | `bidcad-server migrate` | One "Done:" line for each planned change. The old program still answers `bidcad-server health` | Stop. The old program goes on |
| 9 | Ask the old program to end | It ended. It had 30 seconds; the container gets 40 | – |
| 10 | Start the new program | `bidcad-server health` answers, with the new number of the build | Go back |
| 11 | **Trial round** through the public name, with an account of ours and an invented drawing | Log in, open, draw a step, save, read back, download, socket. A call to `/mcp` without permission is refused. The protecting headers are there | Go back |
| 12 | Done. The last three images stay | Watch the alarms of [3](#3-every-day) | Go back |

### The changes of the database come first

They run before the new program starts, while the old one works. Four rules keep that safe ([ADR-0011 §4.3](../adr/0011-hosting.md#43-four-rules-so-that-no-open-tab-loses-work), [migrations](../../crates/server-core/migrations/README.md)):

1. A delivery only **adds**. What is no longer needed is removed two deliveries later at the earliest.
2. No change holds a table for longer than 3 seconds. Otherwise it stops and is made in small pieces.
3. A new form of records is **read** by one delivery and **written** only by a later one.
4. A migration that is in `main` is never edited.

The server serves the pages of the last 14 days, at least of the last two deliveries, and keeps the files of old pages for 30 days. No page reloads by itself.

### What customers notice

Only one program runs at a time, so there is a short gap. Its length is not measured.

| Under way | What happens |
|---|---|
| Drawing, a render, a video, an export | Nothing. It runs in the browser |
| Saving | "Saving" takes longer. The records wait in the browser and go up afterwards |
| An upload | The part that was cut off is sent again |
| A call of an AI | Has 30 seconds. After that the AI is told that it may have happened. New calls are told to come back |
| Logging in, paying | "BidCad is starting, one moment", and the page tries again. Nothing happens twice |
| Somebody opening BidCad for the first time at that moment | The bare error page of the proxy |

### Go back

**Normal case, without any loss:** the old image starts again. It fits the database, because a delivery only adds (a database newer than the program is accepted), and its files of the page are still there.

**Not possible:** beyond a delivery that **removed** something from the database. The script knows that and refuses. Going back past the delivery that first learned to read a new form of records would meet drawings that the older build cannot open.

**Last resort: the copy of the database** of step 7. It is against a mistake of our own. **Everything saved since the copy is lost.** It never happens by itself, only on the owner's word. After it all sessions end, and the comparison with the payment provider runs at once. One such copy is kept beside the daily ones, on the disk of the files, readable by root only. It does not help when the disk dies ([ADR-0011 §4.4](../adr/0011-hosting.md#44-the-way-back)).

A delivery never touches the proxy. A small update of PostgreSQL travels the same way as a delivery.

## 3. Every day

### Background jobs that run by themselves

The server program does its background jobs itself. **When the program is down, none of them runs.** What was due waits until it is up again: each looks for what is due and not for the hour. **Each writes down when it last succeeded**, and the watcher sees when that is too long ago (alarm [*A job did not run*](#a-job-did-not-run)). All are designed unless marked.

| Background job | When | If it does not run | What else you would see |
|---|---|---|---|
| Send the mails that wait (outbox) | All the time, with new tries | Nobody can confirm an account or recover a password | Alarm *Mail* |
| Ask the payment provider about open orders older than 2 minutes | Every 5 minutes, and right after a start | Who paid waits, if the provider's message did not arrive either | Alarm *Payments* |
| Compare all payments with all orders | Once a day | A difference stays unseen and unrepaired | Alarm *Payments*, after 26 hours |
| Make the renewal order; send the reminders (35 and 10 days before a year, 10 before a quarter) and the mail about a new price (25 days before) | Before the period ends | A renewal without its reminder may not count in one state ([N4](../legal/README.md#3-what-the-program-must-do-because-of-the-law)) | Alarm *Late reminder* |
| Pack steps into blocks, check a mark before steps are removed, join a drawing that is passed on | When the mark is there, or 4 MiB (drawing) or 8 MiB (account) wait. One at a time | Rows pile up in the database. Nothing is removed. A passed drawing stays "being prepared" | Alarm *Disk* |
| Remove drawings from the bin | After 30 days; the bytes up to 30 days later | The disk fills, and the privacy text is broken | – |
| Delete what is due: accounts never confirmed (30 days), closed accounts and companies, and what is older than the times of the privacy text ([N9](../legal/README.md#3-what-the-program-must-do-because-of-the-law), [process 20](processes.md#20-an-account-is-deleted)) | Every hour, in small pieces | We keep what we said we delete | – |
| Look at how fast accounts grow; list the high use | Every 5 minutes; the list once a day | A fast growth is seen late | – |
| Send us one mail with the figures and the lists, and how many accounts were closed | Once a day, same hour | We miss the lists | The mail does not come |
| Clear old action keys. **In progress** (P15.2b) | Every hour | The table grows | A warning in the server log |
| Throw away uploads that nobody touched for 24 hours. **In progress** (P15.5e) | Every hour | Room is wasted | – |
| Read all files and compare each with its sum. **In progress** (P15.5e) | Each day a thirtieth of them, so all once in 30 days, and every new one within a day | Damage is found late | Alarm *Damaged file*, when it finds one |

Outside the program:

| What | When | If it does not run |
|---|---|---|
| Watcher | Every minute; reports "fine" every five minutes, "not fine" at once | The listening alarm service sees silence and raises the alarm |
| Daily copy of the database; its weekly trial | Once a day at the quietest hour; once a week | A mistake of ours cannot be taken back. Alarm *A job did not run* |
| Look from outside | Every 5 minutes | The watcher notices after 20 minutes |
| Look for security fixes of the proxy, the database and our libraries | Once a day | *Too old* stays quiet |
| Weekly report of the listening service | Mondays | It is missing from the mailbox: the chain to the mailbox is broken |
| Renewal of the certificate, by the proxy | 30 days before it ends | Alarm *Certificate* |
| Security updates of the machine | By themselves | Not watched by BidCad |

### The daily copy of the database

Designed: P15.19 · [ADR-0011 §4.6](../adr/0011-hosting.md#46-the-daily-copy-of-the-database)

**It is against mistakes of our own, and only that.** It lies on the same machine. If the machine or its disk is lost, it is lost too.

- **Once a day** a timer of the machine has PostgreSQL write a copy onto the disk of the files, readable by root only. The two newest stay.
- **Once a week** the newest is restored into a throwaway database, inside BidCad's share and without a network. Its rows are counted table by table and compared with what was written down when the copy was made. Then it is removed.
- It holds the rows, not the files. The files need no copy for this: they are never written over, and one that is marked for removal stays 30 days.

**To bring back a few rows,** restore the copy beside the real database and take only these. **To go back altogether** is the last resort of [Go back](#go-back): only on the owner's word, and everything saved since then is lost.

### What is watched

Designed: P15.19. The figures the program gives are in progress (P15.2b): answers, server errors, overload answers, savings and slow savings, waits for the database, panics, open requests and jobs, and the time of the last look from outside. They hold numbers only, never a name. Designed on top of that: when each background job last succeeded.

The watcher reports to a service that **listens** for signs of life and to one that **looks in** from outside. They watch each other: a dead watcher is silence; a dead listening service is seen by the watcher, which then sends a mail through BidCad; a dead looking-in service is seen because nothing looked for 20 minutes.

The alarm goes by message on the telephone and by mail to two people. Its text is one plain sentence with the figure and what to do first. It never holds a mail address, a drawing name or a name.

### The alarms

Designed: P15.19. Thresholds from [ADR-0011 §5](../adr/0011-hosting.md#5-alarms). Where the ADR names a first action, it is kept. The rest is the advice of this document.

#### The watcher is silent

- **Sounds when:** the listening service gets no sign of life.
- **Means:** the watcher, the machine or its line is dead. Nothing else is watched then.
- **Do:** 1. Does BidCad answer from outside? If not: [server lost](#the-server-is-lost-altogether). 2. Ask the hosting company about the machine and its line. 3. If BidCad answers, start the watcher and its timer again.

#### BidCad does not answer

- **Sounds when:** twice in a row, from outside or by the watcher through the public name.
- **Means:** customers cannot log in or save. Open tabs draw on.
- **Do:** 1. Was there a delivery? Then [go back](#go-back). 2. Look at the containers, the program's log and the proxy ([fault](#the-server-program-does-not-start)). 3. Is the machine itself there? If not: [server lost](#the-server-is-lost-altogether).

#### Disk

- **Sounds when:** 60 %, again at 80 and 90 % of either disk of BidCad; 85 % of the machine's own disk.
- **Means:** there is time at 60 %. Above 80 % of a disk of BidCad those who sent least in 24 hours go first. In the last 10 % the account that filled most waits; everybody else saves on.
- **Do:** 1. Look at the list of the largest accounts. 2. Make the disk larger ([7](#7-growing)). 3. Look whether the background job that packs and removes runs. For the machine's disk: tell whoever runs the other products; do not delete anything of theirs.

#### An account grows fast

- **Sounds when:** more than 1 GB in an hour.
- **Means:** unusual use, or a mistake of an AI.
- **Do:** 1. Look at which workspace it is. 2. Ask the customer. **Do not lock.** 3. Watch the disk.

#### Memory

- **Sounds when:** 70 % of the share for 15 minutes, or the system ended something. The file cache is not counted.
- **Means:** BidCad is near the edge of its share. What the system ends is inside BidCad, and nothing saved is lost.
- **Do:** 1. Which of the two, program or database? 2. Look at what was under way: uploads, calls of an AI, a background job on files. 3. If it stays: the owner decides about a server of its own ([7](#7-growing)).

#### Processor

- **Sounds when:** 70 % of the share for 30 minutes, or the hosting company takes more than 25 % for others.
- **Means:** everything takes longer. Work of customers is not lost.
- **Do:** 1. Is it us or the hosting company? 2. If it is the hosting company: ask them. 3. If it is us for long: the owner decides ([7](#7-growing)).

#### Errors

- **Sounds when:** 5 answers of the kind 5xx in 5 minutes, or a single panic. "Try again in a moment" (503) is counted on its own.
- **Means:** a defect, or something BidCad needs is away.
- **Do:** 1. Search the server log by the number of the request. 2. Did it start with a delivery? Then [go back](#go-back). 3. Write the defect down with the number, for a test and a fix.

#### Overloaded

- **Sounds when:** people are told "try again in a moment" (503) 5 minutes in a row, and no delivery is running.
- **Means:** one of the lines of the program is full. Nothing is lost: the browser keeps the work and tries again.
- **Do:** 1. The figures say which line: connections to the database, uploads, password hashes, sockets. 2. Look for one account or one address that fills it. 3. See [database full or slow](#the-database-is-full-or-slow).

#### Slow answers

- **Sounds when:** one saving in twenty takes longer than 1 s, for 10 minutes.
- **Means:** people see "Saving" for longer.
- **Do:** 1. Is the machine waiting for its disk? 2. Is the database busy, or a neighbour? 3. See the fault [database full or slow](#the-database-is-full-or-slow).

#### Database

- **Sounds when:** somebody waits more than 2 s for a connection; a transaction is older than 5 minutes; a checksum is wrong.
- **Means:** waits and old transactions slow all. **A wrong checksum means that the disk is dying.**
- **Do, for a wrong checksum:** 1. Stop BidCad. 2. Change nothing. 3. Call both people.
- **Do, otherwise:** 1. Look at what runs long. 2. Look at the disk and the memory. 3. If a delivery came before: [go back](#go-back).

#### Certificate

- **Sounds when:** less than 14 days are left on the certificate really served.
- **Means:** the proxy did not renew it.
- **Do:** 1. Read the log of the proxy. 2. See the [fault](#the-certificate-ends-or-is-wrong). 3. Agree with whoever runs the proxy.

#### Payments

- **Sounds when:** any difference in the daily comparison; a payment not applied after 10 minutes; no comparison for 26 hours.
- **Means:** somebody may have paid and got nothing, or got something without paying.
- **Do:** 1. Read the list of differences ([ADR-0009 §8.2](../adr/0009-web-accounts-sessions-and-ai.md#82-nothing-happens-twice-r-88)). 2. See the [fault](#payment-messages-do-not-arrive). 3. Never set a subscription by hand.

#### Mail

- **Sounds when:** a mail that must never wait is older than 15 minutes; any other is older than a day; half of the reserved part of the day is used; or the mail service refuses us.
- **Means:** new people cannot confirm, others cannot recover, or soon will not.
- **Do:** 1. Look at the mail service. 2. See the [fault](#the-mail-limit-is-reached). 3. Is somebody signing up in bulk?

#### Late reminder

- **Sounds when:** a reminder of a renewal is not out on its day. For the first renewal of a year the last day is the 31st before it.
- **Means:** without it the renewal may not count ([N4](../legal/README.md#3-what-the-program-must-do-because-of-the-law)).
- **Do:** 1. See whether mails go out at all ([fault](#the-mail-limit-is-reached)). 2. Get it out today. 3. If the day has passed: do not charge before the owner has decided.

#### A job did not run

- **Sounds when:** a background job, the daily copy or its weekly trial has not succeeded for twice its usual time.
- **Means:** nobody notices this otherwise. What it stands for is in the tables above.
- **Do:** 1. Read its last line in the server log. 2. For the copy: is there room on the disk of the files? 3. If a delivery came before: [go back](#go-back).

#### Too old

- **Sounds when:** a security fix for the proxy, the database or a library of ours is out for more than 7 days.
- **Means:** a known hole is open.
- **Do:** 1. Read what the fix is for. 2. Plan the update: a delivery, or the agreed visit to the proxy. 3. Try it on the test system first.

#### Direct writing is off

- **Sounds when:** a disk of BidCad does not write directly (`dio` is not `1`), [ADR-0011 §3.2](../adr/0011-hosting.md#32-disk-set-aside-not-only-counted).
- **Means:** "Saved" may no longer be true after an error of the real disk.
- **Do:** 1. Stop taking deliveries. 2. See how the disk was set up after the last start. 3. Set it up again with the unit of P15.19; the mount must fail while `dio` is not `1`.

#### Disk is read only

- **Sounds when:** the system no longer lets BidCad write on one of its two disks.
- **Means:** the disk had an error. Work stays in the browsers.
- **Do:** 1. Stop BidCad. 2. Change nothing. 3. Call both people. See the [fault](#the-disk-of-the-files-is-full-read-only-or-damaged).

#### Damaged file

- **Sounds when:** the file store finds a file that is not what was saved.
- **Means:** one state of one drawing cannot be read. It may be the first sign of a dying disk.
- **Do:** 1. Keep the file as it is. 2. Write down which drawing. 3. Look at the disk. See the [fault](#the-disk-of-the-files-is-full-read-only-or-damaged).

## 4. Faults

All designed, with P15.19 unless said. Each in the same form. Where no record says what to do, the steps are the advice of this document. **In every case: write down the time and what you saw, before you change something.**

### The server program does not start

**How it shows**

- Alarm *BidCad does not answer*. Visitors get an error of the proxy (502), and an open tab says it tries again.
- After a restart of the machine or a delivery.

**What to look at**

- Was there a delivery?
- The server log. It says every wrong thing at once, one sentence each (P15.2b, in progress).
- `bidcad-server check` (changes nothing) and `bidcad-server health`.

| The sentence speaks of | Cause |
|---|---|
| A setting that is missing, a secret file that cannot be read | Settings or the secrets folder |
| "The database cannot be asked" | The database is down, or the name or password is refused |
| "Nobody has prepared this database" or missing changes | Step 5 or 6 of [Start it](#start-it) was not done, or it is the wrong database |
| Rights of a role, row security, permissions | The database was changed by hand, or does not fit this build |
| The folder of the files is missing, not prepared, used by another program | **The disk of the files is not mounted**, or two programs run |

**What to do**

1. After a delivery: [go back](#go-back).
2. Fix the one thing the sentence names, then `check` again.
3. If a disk is not mounted, mount it. **Never use `prepare-files` or prepare an empty folder or a new database to make the program start.** An empty folder must never look like an empty BidCad. That is why the program refuses.

**How you know it is over:** `bidcad-server health` answers, the trial round passes, the alarm is quiet on both sides.

### The database is full or slow

**How it shows**

- "Saving" takes longer. Some requests are told to try again (503).
- Alarms *Database*, *Slow answers* or *Disk*.

**What to look at**

- How full is its disk (`db.img`)? Its memory?
- Do people wait for a connection? The program has 26 connections ([ADR-0009 §8.6](../adr/0009-web-accounts-sessions-and-ai.md#86-bidcads-share-of-the-machine)).
- Is there a transaction older than 5 minutes?
- Is the machine waiting for its disk, or busy with a neighbour?
- Does the background job that packs steps into files run? If it does not, rows pile up.

**What to do**

1. **Wrong checksum:** stop BidCad, change nothing, call both people.
2. **Full:** make its disk larger. This works while it is in use; the script of P15.19 does this. Then find why it filled: the largest accounts, the background job that packs. Removed rows make room for new rows; do not expect the file to become smaller.
3. **Slow:** end the cause, not the database. A restart of BidCad loses nothing saved.
4. **Never** switch off `fsync` or `synchronous_commit` to make it faster: "Saved" would no longer be true.

**How you know it is over:** no waits for a connection, savings below 1 s, the alarm quiet, a trial round passes.

### The disk of the files is full, read-only or damaged

In progress (P15.5e) for what the store does; designed for the disk itself.

**How it shows**

| State | Sign |
|---|---|
| Full | Alarm *Disk* before. Uploads are refused: "the disk is full". Work stays in the browsers |
| Read-only | Alarm *Disk is read only*. Uploads are refused: "the disk cannot be written to". The system does this at the first error of the disk (`errors=remount-ro`, `data_err=abort`) |
| Damaged file | Alarm *Damaged file*. The store reports a file that is not what was saved. It never removes or repairs it |
| Not there | The program does not start |

**What to look at:** the server log (it names the step that failed and the error number), the log of the system about the disk, the size of both disks, `dio`.

**What to do**

1. **Full:** make the disk larger, then look at the largest accounts. Never delete files by hand: the database points at each.
2. **Read-only:** this is an error of a disk, not a setting. Do not mount it writable again first. Treat it like a dying disk: stop BidCad, change nothing, call both people, ask the hosting company about the machine's disk.
3. **Damaged:** keep the file as it is; with no copy outside it is all there is. Write down which drawing. The person who opens it gets the last good state with one line that says so ([ADR-0009 §3.7](../adr/0009-web-accounts-sessions-and-ai.md#37-opening-a-drawing)). Look for a cause in the disk.

**How you know it is over:** an upload ends as saved, `dio` reads 1, the disk is writable, no new damaged file is reported.

### The certificate ends or is wrong

**How it shows**

- Alarm *Certificate* at less than 14 days left. After the end, browsers refuse BidCad and do not let people click past.
- AI programs stop connecting.

**What to look at**

- The end date and the name of the certificate that is **really served**.
- The log of the proxy: did the renewal fail? The issuer no longer warns by mail ([§2.5](../adr/0011-hosting.md#25-certificates)).
- Does port 80 send on to https? Does the name still point to the machine? When there is a domain of our own: does its CAA record still allow this issuer?

**What to do**

1. The certificate belongs to the proxy, which serves all products. Agree with whoever runs it.
2. Fix what the log names. Ask for the renewal again.
3. Do not change the headers of BidCad to get round it.

**How you know it is over:** the served certificate ends later than before, the trial round passes, the alarm is quiet.

### The mail limit is reached

**How it shows**

- Alarm *Mail*. People say that no confirmation or recovery link arrives.

**What to look at**

- How old is the oldest unsent mail, and how many wait?
- Is it the limit of the day or month, or does the service refuse our login?
- The limit of the free plan is checked when it is set up. One such plan allows 100 a day and 3,000 a month ([ADR-0011 §6](../adr/0011-hosting.md#6-mail)).

**What to do**

1. Nothing is lost: mails wait in our queue. **Two lines:** confirming, recovery, change of the mail address, security, and the mails that the law wants at once have a part of the day's number that nobody else may use, so they go on. Reminders, invitations and other notices go out the next day, reminders first ([ADR-0011 §6](../adr/0011-hosting.md#6-mail)). A recovery link lives 30 minutes from being sent, so it does not arrive dead.
2. Look whether somebody signs up or asks for recovery in bulk. The limits are 5 sign-ups an hour per network, and 3 such mails an hour per account with a limit for the day.
3. If even the reserved part is used up, or the service itself fails or refuses: change to another one that costs nothing. It is one secret file (`BIDCAD_SMTP_URL_FILE`) and a restart.
4. A renewal reminder that waits can void a renewal ([N4](../legal/README.md#3-what-the-program-must-do-because-of-the-law)): check that the reminders went out.

**How you know it is over:** no mail of the first line is older than 15 minutes, a real mail to a test address arrives in the inbox.

### Payment messages do not arrive

**How it shows**

- Somebody paid and is not let in. Alarm *Payments*.

**What to look at**

- The list of messages at the payment provider: were they sent, and what did we answer?
- Is the address for messages reachable through the proxy?
- Was the secret of the messages changed on one side only?
- Does the background job that asks every 5 minutes run, and can it reach the provider?

**What to do**

1. Nothing is lost. A message is only a hint: the order was written before the person paid, and a background job asks the provider by itself. The person coming back to the page also triggers the question.
2. Fix the cause: address, secret, or the way out of the machine.
3. Wait for the daily comparison; it applies what slipped through and lists the rest.
4. **Never** make a subscription active by hand, and never charge again.

**How you know it is over:** no open order older than 10 minutes has been paid at the provider, and the comparison has no difference.

### The server is lost altogether

**How it shows**

- Both alarm services. Nobody can log in. Open tabs draw on for up to 12 hours.

**What to look at**

- Ask the hosting company: is the machine or its line off for a while, or are the disks gone?

**What to do if the disks are there**

1. Wait, or restart with whoever runs the other products. Nothing saved is lost.
2. The disks must be mounted before Docker starts, then the database, then the program. A missing disk means no start, not an empty BidCad.
3. For 2 minutes afterwards every session counts as present, so a login still asks before it closes another place. Run the trial round.

**What is true if the disks are gone: there is no copy outside the server for now (R-95).** The daily copies of the database are gone with it. A copy outside is planned and not done ([ADR-0009 §8.7](../adr/0009-web-accounts-sessions-and-ai.md#87-no-copy-outside-the-machine-for-now-r-95)).

| Lost for good | What customers still have |
|---|---|
| All drawings on the server and their history | DXF files they downloaded before, and every PDF, picture, film and export they saved on their computer |
| All placed pictures, plans and files | Their own originals, if they kept them |
| Accounts, passwords, companies, memberships, seats | – |
| Who has paid | The payment provider still has each order, with the workspace and mail address |
| Logs, the log of what people did, secrets on the machine | The owner keeps the secrets of the journals |
| | In a browser: only work not yet sent, locked; finished files not yet saved |

1. **Tell customers at once. The list is at the payment provider:** it has the mail address of everybody who pays, and it is the only list left. Write from an address that does not need our server. An open tab still holds its drawing: **do not close it; download it as DXF first.** Time counts: after 12 hours without contact a tab only shows the drawing.
2. Say plainly what is gone. The [terms](../legal/terms.md) told them before they paid.
3. Build anew: a machine, the proxy, the share and disks, new secrets (the journals secrets from the owner), an empty database, then [Start it](#start-it). The code and the image come from the development computer, not from the lost machine.
4. Find who paid from the provider. Everybody signs up again.

**Work that is locked in a browser stays locked** for an account that is new: its key needs a value of the old account, and that is gone with the database.

**How you know it is over:** the trial round passes, and every paying customer was told.

## 5. Secrets

Designed: P15.19; reading them from files is in progress (P15.2b) · [ADR-0011 §7](../adr/0011-hosting.md#7-secrets)

**Where:** one folder on the machine, `/etc/bidcad/secrets/`, one file each, readable by root and by the one container that needs it. A setting names the file (`BIDCAD_…_FILE`), never the value. **Never** in the repository, the image, a log or a message to an agent. Whoever has root or may command Docker can read them all. They are made on the machine and stay there. **No value stands in any document.**

The program reads its settings once, at the start. So a changed file counts after a restart, which is the short gap of a delivery.

| Secret | For | Change it | If it leaks |
|---|---|---|---|
| **Signing** | Passes and proofs | New secret on the first line; the old one behind it, with the time until which it counts (10 minutes). Restart | Change at once, leave the old one out, `bidcad-server end-all-sessions` |
| **Journals** | Keys of work sealed in the browsers | **Two are valid at a time.** New one on the first line, the older one behind it. Restart. At each login the page seals again with the newer one | With a copy of a browser's storage, sealed work could be opened. Change it at once. The older one goes out when the time is over that the texts for customers name; **they name none yet** ([ADR-0011 §7](../adr/0011-hosting.md#7-secrets)) |
| **Database**, one password for each role (running server: two; changes of the structure; copy) | Access to the database | New password in the database, new file, restart | The database has no port on the machine; still change it, and ask how it got out |
| **Mail login**, which can only send | Sending mails | At the mail service, new file, restart | Somebody can send in our name. Change it at once; tell customers if it was used. Links in mails: `end-all-sessions` makes the open ones void |
| **Payments:** key, and secret of the messages | Acting at the provider; proving its messages | At the provider, which lets both count for a while | Key: withdraw it at the provider at once. Message secret: forged messages are only hints, but change it |
| **Key for delivering.** On the computer that builds, not on the machine | Handing over a build and starting the script, nothing else | New key, the old one struck out on the machine | **Somebody can deliver a false BidCad.** Strike it out at once, compare what runs with a build of your own |
| **Addresses of the alarms** | Reporting "fine" | New check | Somebody could report "fine" and hide an outage. Make a new check |

Change a secret when somebody who could read it leaves, and after a leak. Change each once on the test system, so that it is known to work. Signing and journals are **two** secrets on purpose.

**The owner also keeps the journals secrets** in the password safe. If they are lost, unsent work and finished films in browsers can never be opened again.

**Even more dangerous are the owner's logins** at the seller of a domain, the DNS, the hosting company, the mail service and the payment provider. Each needs a long password of its own and a second factor. When there is a domain, whoever has it has BidCad. The same goes for the access to the machine.

## 6. When data got out

Designed: P15.19, P15.20b; the text is written and not yet practised. **Follow [leak.md](../legal/leak.md)**: it has the times, the laws and the letters. [ADR-0011 §9](../adr/0011-hosting.md#9-when-something-got-out) says how the machine is handled. The clock starts when there is good reason to believe it, not when it is certain.

In this order:

1. Write down the time, who noticed and what was seen, not on the affected machine. Tell the owner.
2. **Stop it:** `bidcad-server end-all-sessions` (in progress, P15.2b) ends every session and every AI, and makes open links in mails void. If the hashes of passwords may be out, add `--new-passwords` (designed, P15.3): the old password alone then opens nothing. Not enough? Take BidCad's route away; the other products run on.
3. **Keep the traces before anything is restarted:** the server logs, `audit_log`, the log of the proxy, the running image, the list of containers.
4. **Change the secrets** of [5](#5-secrets), and the owner's logins if in doubt. Journals: a new one on top, the older one stays for now.
5. Find out who is affected. Whoever was on the machine itself leaves no trace in BidCad: then everybody counts.
6. Tell companies, people and authorities as [leak.md](../legal/leak.md#the-first-hours) says.
7. Write what happened, close the hole, add the test that would have found it.

## 7. Growing

Designed. The measure decides, not a date ([resources.md](resources.md#growing-the-measure-decides-not-a-date), [ADR-0009 §8.3](../adr/0009-web-accounts-sessions-and-ai.md#83-redis-or-not)). The figures are not from a running system; the simulation of P15.23b is still to come.

| Sign | What is made larger | Who decides |
|---|---|---|
| **Disk at 60 %** of either disk of BidCad | That disk: more zeros at the end, while in use (smaller only with a stop). Or a larger disk of the machine. Or old versions move to a storage outside, which must be built first (P15.19b) | The owner, with the figures |
| **Memory or processor at 70 %** of the share for long, or slow answers | A server of its own. It is a move and costs money | The owner, with the figures |
| One server of its own is not enough, or updates must not interrupt | A second process. Both talk through the database (`LISTEN/NOTIFY`) | With that step |
| That is measured as the limit | A store in memory | With that step |
| The proxy is near its memory limit | Its limit, by whoever runs it, before BidCad's connections arrive | The visit of [ADR-0011 §2.1](../adr/0011-hosting.md#21-the-proxy-is-brought-up-to-date-first) |

What is known about room ([storage-figures.md](storage-figures.md)):

- **Database, 10 GB:** the rows of 1,000 people fit with ordinary work. At the limits of 8 MiB for each account they can take up to 15 GB.
- **Files, 30 GB:** 1,000 people like the middle one of the estimate have 18 GB, just where the alarm sounds. That rests on assumptions, not on measurements.
- The copies of the database (two daily ones, one from before a change of structure) lie on the disk of the files and take room there. How much is measured on the test system.

## 8. What is still open

**Waiting for the owner** ([ADR-0011 §0](../adr/0011-hosting.md#0-what-needs-a-yes-first)):

- Which two people get the alarms. Until then nobody does, and [leak.md](../legal/leak.md) has no leader.
- Whether the proxy may be updated. Without it BidCad does not open to the public behind it.
- How the program gets to the server: as an image, or as a service of the system.

**The domain** (R-97: none is bought for now). BidCad then has a name below the one that the machine already has from the hosting company ([ADR-0011 §2.6](../adr/0011-hosting.md#26-the-name-until-there-is-a-domain)); whether a certificate is given out for it is tried with the test system. A domain of our own is advised before the first customers with confidential plans; the owner decides when. Everything here that needs a domain is marked "when there is one": the switch against floods ([ADR-0011 §8](../adr/0011-hosting.md#8-when-bidcad-is-attacked-with-floods-s9)), the CAA record and mail under our own name. When it comes, sign-ins and AI connections made with the old name are made again.

**Belongs to a task, and must cost nothing fixed** (R-97): which mail service (P15.3), which payment provider (P15.11).
