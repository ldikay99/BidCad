# ADR-0011: Hosting: how BidCad stands on the company's server, and how a new version gets there

- **Status:** Proposed on 2026-12-24. It waits for the answers of §0.
- **Date:** 2026-12-24
- **Related:** [REGLAS.md](../../REGLAS.md) R-22, R-61 to R-95 · [plan.md](../../plan.md) phase 15 (P15.19) · [the server, measured](../architecture/server-baseline.md) · [the plan of resources](../architecture/resources.md) · [ADR-0006](0006-local-runtime-and-ports.md) (development, unchanged) · [ADR-0009](0009-web-accounts-sessions-and-ai.md) (what is hosted; above all §8.4 to §8.7, §9.4 and S8, S9, S10 of §10)

Words used here with one meaning only:

| Word | Meaning |
|---|---|
| **The program** | BidCad's one server process (`apps/server`). |
| **The proxy** | The reverse proxy (Traefik) that already serves ports 80 and 443 of the machine for all products. |
| **The share** | What BidCad may use of the machine, enforced by the system (§3). |
| **Delivery** | Bringing a new version of BidCad to the server (§4). |
| **The watcher** | A small script on the machine that looks every minute and reports to an alarm service outside (§5). |

## Context

- BidCad runs on the company's own server (R-91): 4 cores, 16 GB, shared with 49 containers of other products whose memory limits add up to 43 GB, six of them without any limit. The computer of the person does all work in 2D and 3D (R-90). No running cost that is not necessary, no copy outside for now (R-95).
- ADR-0009 fixes what the program needs from its place: seven points of the proxy (§8.4), a share of 3 GB, 1.5 cores and 40 GB with a database of its own (§8.6), and what must be true before the first confidential plan is stored (§9.4).
- **Nobody looked at the server for this record.** What has to be known from there is a list with commands in §12. What follows was looked up at the source, or tried out on 2026-12-24 with the two real versions of the proxy, 3.5.6 and 3.8.3, on a development computer.

Four things were found that change the plan:

1. **The proxy is out of support.** Its line 3.5 has had no fixes since 7 November 2025. Holes published since then touch exactly what BidCad relies on (§2.1).
2. **Images of BidCad's own programs are still forbidden** by R-22 and D-07, "until the owner asks". Hosting makes the question due (§0).
3. **The proxy's ready-made limit per name can be avoided.** It counts `name`, `name:444` and `name.` as three different names. Tried on both versions: with the limit full, the other spellings still got in (§2.3).
4. **The proxy cuts off every body that takes longer than 60 s to arrive.** A 32 MB part from a slow line would never finish (§2.2, point 4).

## Decision

### 0. What needs a yes first

| Question to the owner | Why | If the answer is no |
|---|---|---|
| May the proxy be brought to a supported version? All products of the machine are away for a moment, once | §2.1. Its holes endanger the other products as much as BidCad | BidCad does not open to the public behind it. Way out: "BidCad does its own encryption" under Alternatives, with more parts and less protection |
| May BidCad's program be delivered as an image (R-22)? | One closed package without tools inside, limits and way back are simple, and everything else on that machine works that way | It runs as a service of the system with the same share. It works, but everything on the machine is in its reach unless each thing is forbidden one by one |
| ~~Mail~~ **Answered 2026-12-25 (R-97): what costs nothing** | §6 | – |
| Which two people get the alarms? | §5 | One person, and nobody when that one is away |

### 1. What stands where

```mermaid
flowchart TB
  person["Browser of a person<br/>does all 2D and 3D"]
  ai["AI program of the person"]
  outside["Two free alarm services<br/>one listens, one looks in"]
  mail["Mail service of the company"]
  pay["Payment provider"]

  subgraph machine["The company's server"]
    proxy["The proxy, for all products<br/>ports 80 and 443, certificates"]
    others["The other products"]
    watcher["Watcher<br/>every minute"]
    subgraph share["BidCad's share: 3 GB, 1.5 cores"]
      app["The program<br/>1 GB, 1 core"]
      db["PostgreSQL 18<br/>2 GB, half a core"]
    end
    subgraph disk["BidCad's disk: 40 GB, set aside"]
      dbdisk["Database<br/>10 GB"]
      files["Files of drawings<br/>30 GB"]
    end
    test["Test system<br/>share, database and disk of its own"]
  end

  person -->|"https, socket"| proxy
  ai -->|"/mcp"| proxy
  proxy --> others
  proxy -->|"network only for these two"| app
  proxy -.-> test
  app -->|"network without a way out"| db
  db --> dbdisk
  app --> files
  app -->|"mail to be sent"| mail
  app -->|"questions about payments"| pay
  pay -->|"messages"| proxy
  watcher -->|"looks at"| share
  watcher -->|"looks at"| disk
  watcher -->|"signs of life and alarms"| outside
  outside -->|"looks in every 5 minutes"| proxy
```

Nothing of BidCad is reachable from the internet except through the proxy. PostgreSQL has no port on the machine at all.

### 2. Behind the proxy

#### 2.1 The proxy is brought up to date first

| Published hole in 3.5 | What it means here |
|---|---|
| CVE-2026-71324: under certain conditions a visitor can make another one receive the wrong answer | A stranger's page could show content of a customer. Against R-64 |
| CVE-2026-29054: a visitor can remove the headers with their own address | Tried: works in 3.5.6, no longer in 3.8.3. §2.4 holds in both |
| CVE-2026-27141: certain HTTP/2 frames stop the whole proxy | One stranger stops all products |
| CVE-2026-88009: a request is judged by one path and passed on with another | Limits by path can be avoided |

They are examples; the list is long, and several entries say outright that 3.0 to 3.6 will not be repaired. **BidCad's public name goes behind this proxy only when it is on a supported line: 3.8, at least 3.8.3.** Each line gets fixes for about six months only, so it must also **stay** up to date: whoever runs it updates within a week after a security fix, and the watcher reports when it is older (§5).

**One visit to the proxy, agreed with whoever runs the other products,** does everything that touches them. After that no delivery of BidCad touches the proxy again:

1. Update to 3.8 after reading its notes on changes, with the old version ready to return.
2. Join a new network `bidcad-edge` with a fixed address in it, written in the proxy's own compose file. Joined by hand it would be lost the next time the proxy is made anew.
3. Read routes from a folder (file provider), if it does not do so yet. BidCad's route is one file there.

#### 2.2 The seven points of ADR-0009 §8.4

| | Point | Tried on 3.5.6 and 3.8.3 | What we do |
|---|---|---|---|
| 1 | Holds the certificate | – | §2.5 |
| 2 | Passes sockets on | Yes; one that was silent for 100 s was still open | Nothing. **The program must close its side as soon as the other one is gone** (§2.3) |
| 3 | Does not collect the answers of `/mcp` | A stream of 90 s arrived piece by piece, an answer after 75 s of silence too, over HTTP/1.1 and HTTP/2 | None of the proxy's helpers `compress` or `buffering` on BidCad's routes. The program sends a sign of life every 15 s anyway |
| 4 | Lets bodies of 32 MB through | Yes. **But a body that takes longer than 60 s is cut off** (504 at 60 s) | The browser makes the parts so small that each takes about 15 s on this line: it starts with 1 MB, goes down to 256 KB and never above 32 MB. No setting of the proxy changes for the others |
| 5 | Closes nothing that was silent for less than 60 s | Confirmed by 2 and 3 | Nothing |
| 6 | Throws away an address the visitor sent | `X-Forwarded-For` and `X-Real-Ip`: yes. `Forwarded` and `CF-Connecting-IP`: **no, they are passed on** | §2.4 |
| 7 | Has a limit for BidCad's name | The ready-made one can be avoided | §2.3 |

**A body that waits unread** (ADR-0009 §5.5, §8.6: "whoever is too fast waits") falls under the same 60 s. Tried with a program that starts to read after 75 s: up to 1 MB arrived complete, because it fits into what lies in between; 16 MB broke off. So calls of an AI, which are at most 1 MiB, may wait as designed. **An upload never waits unread for more than 20 s**; then it gets 503 with a time to try again and waits in the browser.

#### 2.3 The route, with limits that hold

```yaml
http:
  routers:
    bidcad-ai:
      rule: "Host(`NAME`) && Path(`/mcp`)"
      entryPoints: [websecure]
      middlewares: [bidcad-ai-line, bidcad-ai-limit]
      service: bidcad
      tls: { certResolver: RESOLVER, options: bidcad }
    bidcad:
      rule: "Host(`NAME`)"
      entryPoints: [websecure]
      middlewares: [bidcad-web-line, bidcad-web-limit, bidcad-web-half]
      service: bidcad
      tls: { certResolver: RESOLVER, options: bidcad }
  middlewares:
    # The limit counts by a header that we set ourselves, not by the name the visitor wrote.
    bidcad-ai-line:   { headers: { customRequestHeaders: { X-Bidcad-Line: ai } } }
    bidcad-ai-limit:  { inFlightReq: { amount: 2100, sourceCriterion: { requestHeaderName: X-Bidcad-Line } } }
    bidcad-web-line:  { headers: { customRequestHeaders: { X-Bidcad-Line: web } } }
    bidcad-web-limit: { inFlightReq: { amount: 1600, sourceCriterion: { requestHeaderName: X-Bidcad-Line } } }
    bidcad-web-half:  { inFlightReq: { amount: 800, sourceCriterion: { ipStrategy: { ipv6Subnet: 64 } } } }
  services:
    bidcad: { loadBalancer: { servers: [{ url: "http://bidcad-app:47320" }] } }
tls:
  options:
    bidcad: { minVersion: VersionTLS12 }
```

This file was tried on both versions with small numbers in place of the real ones.

- **Two lines.** AI calls have 2,100 places (the program's own 2,000 and some for its refusals), everything else 1,600 (1,000 sockets and 600 requests). So AI calls never take the places of saving. Above that the proxy answers 429, and the other products notice nothing.
- **One address gets at most half** of the second line. Not of the first: AI programs on the web call for many customers from the few addresses of their maker, and a limit per address would be the limit of speed that R-87 forbids.
- The proxy decides nothing about rights. If a path reaches the wrong line, only the wrong counter counts.
- **Places must be given back.** The newer proxy passes on that a visitor has gone but waits for the program to close as well. Tried on 3.8.3: with a program that did not close, the places were still taken after 45 s and the line stayed full; with one that does, they were free at the next look. So the program closes a socket as soon as the other side is gone, or when two signs of life (every 20 s, ADR-0009 §2.4) stay unanswered.
- **What the limit does not hold:** connections that never get as far as a request. They hit the front door of all products. That is §8.

**The route is a file and not a label on the container,** because a label disappears with its container. While the program restarts, the proxy would then answer "404 not found", which a page could take for "this drawing does not exist". With a file it answers 502. In both cases **a page believes a 401, 403 or 404 only if it carries BidCad's own form of error** (RFC 9457). Everything else means "not reachable, I try again".

#### 2.4 The address of the visitor

The program needs it for the counters of ADR-0009 §1 and the networks of §2.1.

- It takes the **last entry of `X-Forwarded-For`**, and only on a connection that comes from the fixed address of the proxy (`BIDCAD_TRUSTED_PROXY`). No other header is ever looked at. If the entry is missing, or somebody else is calling, the answer is 400.
- `bidcad-edge` has only two members, the proxy and the program. So no other container reaches the program directly.
- **IPv6 only after a test.** If the proxy's network in Docker has no IPv6, every visitor who comes by IPv6 shows up with the same internal address. All of them would share one counter of ADR-0009 §1: after fifty wrong passwords of one stranger, nobody could log in from a new browser over IPv6. Until §12 shows a real address, BidCad's name gets no IPv6 record. Everybody reaches it by IPv4.
- S8 is a test against the real proxy: it sends all five spellings, also twice and with `Connection: x-real-ip`, and the program must still name the true address.

#### 2.5 Certificates

The proxy gets them free of charge and renews them 30 days before they end. The issuer shortens them from 90 to 64 days on 10 February 2027, and to 45 days in 2028. The renewal fits both. The issuer used to warn by mail when a renewal had failed; it stopped that in 2025. So the watcher looks at the certificate that is really served (§5). In the DNS a CAA record says that only this issuer may give one out for our name. Port 80 only sends on to https; if the proxy does not do that for everybody, BidCad's file gets a route for it.

### 3. The share, and what enforces it

#### 3.1 Memory and processor

One unit of the system, `bidcad.slice`, holds everything of BidCad, and each container has its own limit inside it.

```ini
# /etc/systemd/system/bidcad.slice
[Unit]
Description=BidCad's share of this machine
[Slice]
MemoryMax=3G
MemorySwapMax=0
MemoryLow=3G
CPUQuota=150%
TasksMax=1024
```

| Line | Protects | How |
|---|---|---|
| `MemoryMax` | The others from BidCad | Above 3 GB the system ends something **inside** BidCad, never outside |
| `MemoryLow` | BidCad from the others | When memory gets short, the system takes it back everywhere else first. Not `MemoryMin`: that would rather end other products than touch BidCad's cache |
| `CPUQuota` | The others from BidCad | At most 1.5 of 4 cores |
| A slice of its own at the top | BidCad from the others | With everybody at full load the time is divided among the slices, not among 51 containers. Beside one other busy slice BidCad gets its 1.5 cores in full |

| Setting of the containers | The program | PostgreSQL |
|---|---|---|
| Memory, no swap | 1 GB (works in 0.7, ADR-0009 §8.6) | 2 GB |
| Processor | 1 | 0.5 |
| Processes | 256 | 128 |
| Open files | **16,384**; the usual 1,024 would end at a thousand sockets | 4,096 |
| When the whole machine runs out of memory | Normal: it comes back in a moment and loses nothing | The system looks elsewhere first (`oom_score_adj: -300`) |
| Rights | A user of its own, not root; no extra rights (`cap_drop: ALL`, `no-new-privileges`); file system read only | The same, with the user of the image |
| Time to end | 40 s (Docker's usual 10 s would cut off the 30 s of §4.2) | 60 s |
| Log | 10 MB, 5 files. Without this it grows without end | The same |
| Networks | `bidcad-edge`, `bidcad-data` | Only `bidcad-data`, which has no way out |

**A name with a dash is a trap:** `bidcad-test.slice` would lie *inside* `bidcad.slice` and eat from its 3 GB (tried out). The test system is therefore called `bidcadtest.slice`.

**PostgreSQL** is set up to stay below its 2 GB: `shared_buffers` 512 MB, `work_mem` 8 MB, `maintenance_work_mem` 128 MB, no parallel workers in queries, no `jit`, 2 autovacuum workers, `max_connections` 40 (26 of the program, the rest for delivery, watcher and repair), `max_wal_size` 1 GB, `temp_file_limit` 1 GB, `shm_size` 256 MB. Checksums are on, as in every new database of version 18. `fsync` and `synchronous_commit` stay on. P15.23b confirms these values or corrects them.

#### 3.2 Disk: set aside, not only counted

Docker has no limit for a folder on an ordinary disk. So BidCad gets **two files of fixed size, each used as a disk of its own**: `db.img` with 10 GB and `files.img` with 30 GB.

- They are written full once, with zeros, so the room really belongs to BidCad. **When another product fills the machine's disk, BidCad saves on; when BidCad fills its own, the others notice nothing.** Both directions at once, and no other setting of the machine is touched.
- Two files and not one, because a full folder of drawings must not stop the database.
- "On the disk" holds only with **direct writing past the memory of the machine** (`losetup --direct-io=on`, `/sys/block/loopN/loop/dio` must read `1`). Without it the file underneath goes through the machine's memory, one flush covers all of it, and an error of the real disk is told once, to whoever flushes first: that one is told "failed", and another one, whose bytes were lost, "saved" (security review of P15.5e, 2026-12-25, reasoned from `loop.c`). It also makes the reading back of a file a reading of the disk and not of the memory. ADR-0009 §3.6 counts on it.
- Because of this the device is set up by a small unit of its own before the mount, which fails when `dio` is not `1`; the mount then waits for it instead of using the option `loop`. An alarm tells when `dio` is ever `0`. To be proven on the test system (P15.19), with an error of the disk made on purpose.
- The file system stops writing at the first error of its own (`errors=remount-ro`); the storage then refuses new files and says so.
- They can be made larger while in use (more zeros at the end, `losetup -c`, `resize2fs`). Smaller only with a stop.
- In `/etc/fstab` with `nofail,nodev,nosuid,noexec,errors=remount-ro,x-systemd.before=docker.service` and `x-systemd.requires=` the unit above. `nofail`, because the machine must start for the others even if this disk is damaged.
- **An empty folder must never look like an empty BidCad.** If a disk is missing at start, Docker would create an empty folder in its place and PostgreSQL would begin a new database in it. Therefore the containers use a folder *inside* the disk and may not create it (`create_host_path: false`): no disk, no start, alarm. And the program refuses to start with a database that nobody has prepared by hand.

Measured is what `df` says about both disks, each minute, by the watcher and by the program (its rules at 60, 80 and 90 %, ADR-0009 §3.6).

**Not shared out: the speed of the disk.** Nothing on that machine does so today, and whether a limit would count for the right one with a disk inside a file is not certain. What BidCad writes at once is bounded by ADR-0009 §8.6 (uploads, one job at a time), and the watcher looks at how long everybody waits for the disk. The short test on the real machine (P15.23b) measures it.

#### 3.3 The wall towards the neighbours

| From | To | What holds |
|---|---|---|
| Another container | PostgreSQL | No port on the machine; a network with only two members; password (SCRAM) |
| Another container | The files, the secrets | No other container is given these folders; they belong to users of BidCad |
| Another container | The program | Only through the public name, like everybody on the internet |
| The program, tricked by a false address (ADR-0009 §5.2) | Neighbours, the machine | The check in the program; as a second wall the firewall refuses new connections from `bidcad-edge` to private addresses and to the machine itself |

**What this wall does not hold.** Whoever may command Docker on the machine is its master and sees everything. That includes any container that was given Docker's socket. §12 looks for them. The six containers without a limit can still fill the memory; BidCad is protected as far as it can be, but **they should each get a limit**. That is for whoever runs those products to do.

### 4. Delivery

#### 4.1 Where the image is made, and what is checked

- **On the development computer,** from a clean copy of the commit on `main` that passed the full gate in three browsers. The gate runs there anyway. No build service, no registry, no cost, and no further company that could put something on our server.
- The image starts from nothing (`scratch`) and holds the program, which needs no other library, the list of certificate issuers, and the pages. No shell, no tools (ADR-0009 §8.5). If P15.23b finds the program too slow in memory without the usual C library, a base with only that library takes the place of `scratch`.
- Before it leaves: the gate, `server_has_no_engine`, the checks for known holes (`cargo audit`, `cargo deny`, `pnpm audit`), and the **test of the image**: one program and nothing else, not root, no fixed test session, does not start with missing or senseless settings.
- Its number is never used twice. It travels as a file over the existing SSH access, with its SHA-256. The server compares it before loading.
- PostgreSQL comes from its makers' image, with version and digest. Small updates of version 18 travel the same way as a delivery.

#### 4.2 The way of a new version

```mermaid
sequenceDiagram
  participant D as Development computer
  participant S as Server, script
  participant O as Old program
  participant N as New program
  participant B as Open tab
  D->>D: gate green, build image, test image
  D->>S: test system first, then the image and its SHA-256
  S->>S: sum right? room on the disk? no alarm open?
  S->>S: lay the new page files beside the old ones
  S->>N: check: settings, roles, rights, planned changes
  N-->>S: fine, ends again
  Note over O,B: everybody works on, nothing has changed yet
  S->>S: only if the structure changes: copy of the database
  S->>N: migrate: only adds, old program goes on
  S->>O: please end
  O-->>B: close socket, "restarting"
  O->>O: 30 s to finish what is under way
  Note over B: draws on, records wait sealed in the browser
  S->>N: start
  B->>N: connects after a random delay, sends what waited
  S->>N: trial round with the house account
  alt all good
    S->>S: done, keeps the last three images
  else anything wrong
    S->>N: end
    S->>O: start the old image again
    S->>D: alarm
  end
```

- **One program at a time.** Two at once would be safe for the data (ADR-0009 §8.3), but a call of an AI could arrive at one while the tab is connected to the other. The price is a gap: the start itself, and up to 30 s for what was under way.
- **The check before** runs the new program beside the old one without giving it any work. So a wrong password, a missing file or a wrong right is found while everybody still works with the old one.
- **The trial round** goes through the public name, with an account of ours and an invented drawing: log in, open, draw a step, save, read back, download, socket, and a call to `/mcp` without permission that must be refused.
- **When:** at the quietest hour the watcher's figures show, never while an alarm is open. Only the orchestrator delivers.

What an open tab notices:

| What is under way | What happens |
|---|---|
| Drawing in 2D or 3D, a render, a video, an export | Nothing. It runs in the browser |
| Saving | "Saving" takes longer. Records wait in the sealed journal and go up afterwards |
| An upload | The part that was cut off is sent again; the same part twice is the same part |
| A call of an AI | Those that began have 30 s; what does not finish ends as `may-have-run`. New ones are told to come back |
| Logging in, paying | "BidCad is starting, one moment", and the page tries again with the same key. Nothing happens twice (R-88) |

#### 4.3 Four rules, so that no open tab loses work

1. **No page reloads itself.** It says "A new version is ready" with a button. Whoever does not press gets it when all tabs of BidCad were closed once. This is how the page behaves today (`apps/web/src/pwa/registration.ts`).
2. **The server serves the pages of the last 14 days,** at least of the last two deliveries. Until then the API only gets additions. Each tab says which build it is (`hello {build}`), so we see which ones are still out there. An older page saves what it has and then asks to be loaded again. The files of old pages stay on the server for 30 days. That is necessary: when somebody presses the button in one tab, the browser throws away the stored files of the old version (`apps/web/src/sw/core.ts`), while the other tabs go on with it and fetch some parts only when they need them, such as the render.
3. **The structure of the database only goes forwards, in two steps.** A delivery adds; what is no longer needed is removed two deliveries later at the earliest. No change may hold a table for longer than 3 s; otherwise it stops and is made in small pieces.
4. **A new form of records is first read, then written** (ADR-0009 §3.1). One delivery can read it, a later one starts to write it. Otherwise the way back would meet drawings that the older pages cannot open.

#### 4.4 The way back

- **To the version before, at any time and without loss:** the old image starts again. It fits the structure of rule 3 and the records of rule 4, and its page files are still there. It is not possible beyond a delivery that removed something. The script knows that and refuses.
- **The copy of the database** made before a change of the structure is the last resort against a mistake of our own. Going back to it **loses everything saved since then**, so it never happens by itself, but only on the owner's word. After it all sessions end, and the comparison with the payment provider runs at once (ADR-0009 §8.7). One such copy is kept, on the disk of the files, readable by root only. It is no help against a dead disk (R-95).

#### 4.5 The files of the program: compressed beforehand, kept by the browser

- **Compressed once, when the image is made:** each file as Brotli (strongest level) and gzip, with what Node brings along, so no new library. The server only picks the one the browser takes. The engine alone goes from 18.6 MB to **5.1 MB** ([performance.md](../performance.md); ADR-0009 §8.4 still says 3.3). For 300 people and a delivery a week that is about 1.5 GB a week, still nothing for the line.
- Never while answering: that work belongs to the build and not to the processor that all products share. The proxy must not do it either; its `compress` had three holes in the last two months of this year.
- Each name contains the digest of its content, so a file never changes: `Cache-Control: max-age=31536000, immutable`, `public` for `frame`, `private` for `app` and `use`, which are only sent to whoever may have them (ADR-0009 §4.2). The page itself and `sw.js`, which keeps the files in the browser, are `no-cache`, so a new version is found at the next opening. `Vary: Accept-Encoding`. The engine goes out as `application/wasm`, so that the browser translates it while it still arrives.
- **The headers that protect the page come from the program, all of them and on every answer:** `Cross-Origin-Opener-Policy`, `Cross-Origin-Embedder-Policy` (ADR-0002 §7), `Content-Security-Policy`, `Strict-Transport-Security`. The plan had left them to the proxy. There they would lie in settings that others look after, and nobody would notice if they were gone. The trial round of §4.2 looks for them.
- The folder of the pages is outside the image, read only for the program, and only the delivery writes into it. So a program that was taken over cannot change the pages of the customers.

### 5. Alarms

**One script, two free services, no monitoring system.** Prometheus, Grafana and the like would need memory on a machine that has little, and somebody to look after them.

- **The watcher** is a small script with a timer of the system, every minute, on the machine but outside the containers, with a user that may read figures and nothing else. The program gives it its own figures on a second port that only the machine itself can reach: numbers, no names, no content.
- **Healthchecks.io** (free up to 20 checks) *listens*: every kind of alarm is a check there. The watcher reports "fine" every five minutes and "not fine" at once. **Silence is an alarm too.**
- **UptimeRobot** (free, 50 addresses every 5 minutes, business use allowed by its terms) *looks in* from outside, as a customer would.

| Alarm | Sounds when | First thing to do |
|---|---|---|
| **BidCad does not answer** | Twice in a row, from outside or by the watcher through the public name | Was there a delivery? Then back (§4.4). Otherwise look at the containers and the proxy |
| **Disk** | 60 %, again at 80 and 90 % of either disk of BidCad; 85 % of the machine's | The list of the largest accounts; more room (§3.2) |
| **An account grows fast** | More than 1 GB in an hour | Look and ask, do not lock (ADR-0009 §3.6) |
| **Memory** | 70 % of the share for 15 minutes, or the system ended something. Counted without the file cache, which always fills up and is given back | Which of the two? Owner decides about a server of its own (ADR-0009 §8.3) |
| **Processor** | 70 % of the share for 30 minutes, or the hosting company takes more than 25 % for others | The same |
| **Errors** | 5 answers of the kind 5xx in 5 minutes, or a single panic | The log, by the number of the request |
| **Slow answers** | One in twenty savings takes longer than 1 s, for 10 minutes | Waiting for the disk, the database, or a neighbour? |
| **Database** | Somebody waits more than 2 s for a connection; a transaction older than 5 minutes; a wrong checksum | For the checksum, which means that the disk is dying: stop BidCad, change nothing, call both people |
| **Certificate** | Less than 14 days left on the one really served | The log of the proxy |
| **Payments** | Any difference in the daily comparison; a payment not applied after 10 minutes; no comparison for 26 hours | ADR-0009 §8.2 |
| **Mail** | The oldest unsent one is older than 15 minutes, or the mail service refuses us | The mail service |
| **Too old** | A security fix for the proxy, PostgreSQL or a library of ours is out for more than 7 days | Update |

"Too old" is looked at once a day, by the versions that were written down at the last delivery and at the last visit to the proxy.

**To whom:** by chat message on the telephone (Healthchecks.io sends to Telegram, for example) and by mail to two people the owner names. The text is one plain sentence with the figure and what to do first. It never contains a mail address, the name of a drawing or of a person. Once a day at the same hour BidCad sends **one** mail with the figures and the lists of ADR-0009 (high use, many parallel pens, many separate versions).

**Who notices when the alarm itself is dead?** The three watch each other in a ring:

| Dead | Who notices, and how |
|---|---|
| The watcher, the machine or its line | Healthchecks.io: silence |
| Healthchecks.io, or somebody deleted a check | The watcher: the answer is not exactly "OK". For a check it does not know the service says "OK (not found)". Then the alarm goes out as a mail of BidCad |
| UptimeRobot | The watcher: the program has not seen its look from outside for 20 minutes |
| The person who does not look | Healthchecks.io repeats its mail for as long as something is down, and the second person gets it too |

Its weekly report on Mondays shows that the chain still reaches the mailbox.

### 6. Mail

**Decided 2026-12-25 (R-97): nothing is paid for mail.** In this order: a further address in the mail service the company already has, if that costs nothing; otherwise the free plan of a sending service that puts no advertising of its own into the mails (one of them allows 3,000 a month and 100 a day, to be checked at its own page when it is set up; enough, because mails go out only for confirming, recovering and notices); last, a server of our own. All three speak ordinary SMTP, so changing is one address in the settings. When the free amount of a day is used up, mails wait in our own queue and go out next day, recovery and confirmation first, and we are told. The comparison below stands; its paid mailbox is not taken.

**The way that arrives best is the mail service the company already has,** with an address of BidCad's own domain, by ordinary encrypted SMTP with a login. **Not from a mail server of our own.** ADR-0009 §1 says "by plain SMTP from our own server, without a paid service" and leaves the question of arrival to this record. The program stays the same, only the address in `BIDCAD_SMTP_URL` is another one.

| | Own server | The company's mail service |
|---|---|---|
| Running cost | None | None, or one more mailbox there: from 7 US dollars a month (below) |
| Does it arrive? | **Uncertain.** The receivers judge the address, and at a hosting company that address has a past and neighbours that are not ours. Google says so itself: everybody who shares an address shares its reputation | Yes, as well as the company's letters today |
| Needed at the hosting company | A name for the address (PTR) that matches in both directions, and port 25 outwards, which many close | Only port 587 outwards |
| Work | Watching block lists, receiving returns, starting slowly, updates, one more program open to the internet | None |
| When it fails | A new customer cannot confirm the account and does not know why | Rare |

A confirmation that lands among the unwanted mail is a customer lost before the first day, and a recovery that lands there is one who paid and cannot get in. Even 7 dollars a month are little against that.

**What both need,** as entries in the DNS of BidCad's domain:

| Entry | Says |
|---|---|
| **SPF** | Who may send for this domain: only the mail service |
| **DKIM** | The key with which each mail is signed, 2048 bits |
| **DMARC** | What to do with mails that fail both. First only report, after two clean weeks refuse them. So nobody can write to our customers in our name |
| **MX** | Where answers arrive. An address that cannot receive looks suspicious |

- **To look up first: which service is it?** *Google Workspace* passes on up to 10,000 mails per day and user. For a sender of a second domain, which BidCad's is, its rules ask for a user of its own there: that is one mailbox, and we need one for `help@` anyway. Whether a further name for a person who already has a mailbox is enough, and costs nothing, is tried when it is set up. *Microsoft 365* switches off sending with user and password at the end of January 2027 unless the administrator switches it on again, and will end it later. If it is that one, the program needs its modern sign-in (OAuth), and D has to know before it begins.
- **Sender** `BidCad <no-reply@…>`, answers to `help@…`, which a person reads. Text and simple HTML, no counting of openings, no rewriting of links (the secret part stands behind `#`).
- **Before opening:** one real mail of each kind to a mailbox at each of the large mail companies. It must be in the inbox, and its head must say `spf=pass dkim=pass dmarc=pass`.
- Receipts and invoices are sent by the payment provider, not by us.

### 7. Secrets

They lie in one folder on the server, `/etc/bidcad/secrets/`, one file each, readable by root and by the one container that needs it, where they appear read only. The settings name the **file** (`BIDCAD_…_FILE`), not the value, because whatever is an environment variable is shown by `docker inspect` to everybody who may use Docker. They are never in the repository, in the image, in a log or in a message to an agent.

**Who can read them:** root of the server, and whoever may command Docker there, which is the same. §12 counts these people. Nobody else needs them, the orchestrator included: they are made on the server and stay there.

| Secret | For | Changing it | What people notice |
|---|---|---|---|
| Signing | Passes and proofs (ADR-0009 §2.1) | New file; the old one counts for 10 more minutes | Nothing |
| **Journals** | The keys of sealed work in the browsers (ADR-0009 §3.5) | **Never replaced, only added to.** The new one seals, all old ones still open | Nothing. If it were lost: unsent work and finished films in the browsers could never be opened again |
| Database, one password per role | §4.1 of ADR-0009 | New password, new file, restart | The gap of a delivery |
| Mail login | §6 | At the mail service, new file, restart | Nothing |
| Payments: key, and the secret of its messages | ADR-0009 §7 | At the provider, which lets both count for a while | Nothing |
| Addresses of the alarms | §5 | New check | Nothing |

- Signing and journals are **two** secrets, although one would do, because the first must be easy to change after a leak and the second must not get lost.
- Changed when somebody who could read them leaves, after a leak (§9), and each once on the test system, so that it is known to work.
- **The journals secret is also kept by the owner,** in the password safe with the logins below. It contains nothing of a customer and is not the copy of R-95.
- **More dangerous than all of these are the owner's logins** at the seller of the domain, the DNS, the hosting company, the mail service and the payment provider. Whoever has the domain has BidCad. Each needs a long password of its own and a second factor. That costs nothing.

### 8. When BidCad is attacked with floods (S9)

**What the hosting company holds off, usually:** floods of senseless packets, free and by itself. If that is not enough, some switch the attacked address off for hours, and with it all products on it. A flood of **proper requests** usually gets through to us. What ours really does has to be asked (§12).

**What is there from the first day, at no cost:** the limits of §2.3, refusing before the database is asked (ADR-0009 §8.6), and the switch below, prepared.

**The switch.** The free service in front (ADR-0009 §8.4) is made ready but does not see any traffic:

1. **From the start** BidCad's domain has its DNS at that service, set to "DNS only": it answers where BidCad is, and nothing passes through it. This has to be so from the start, because the free plan only works with their name servers, and moving a domain in the middle of an attack takes far too long.
2. **The second address costs nothing if the machine has IPv6:** one more address from its own block. It stands in no DNS entry and is used for nothing else. If there is no IPv6, or the service cannot use it alone, it is one more IPv4 address from the hosting company. The rehearsal shows which.
3. **Switching:** the entry gets the second address and is set to "proxied"; BidCad's route accepts only the published addresses of that service (``Host(`NAME`) && ClientIP(…)``, tried: a direct visitor gets 404); the program is told `BIDCAD_FRONT=on` and then takes the visitor's address from the service's header, **only if** the last entry of `X-Forwarded-For` is one of the service. Protection against robots is switched off for `/mcp`, otherwise AI programs stay outside. The entry is given a life of five minutes from the start, so after that time everybody goes the new way.
4. **Back** in the same order as soon as it is over, and a new second address is taken.

While it is switched, that company could read everything. The privacy text says so (P15.20), and the owner is told each time.

**What the second address cannot do.** It lies on the same machine and the same line. It helps against floods of requests to BidCad's name, and when the hosting company switches off the first address. It does not help when the flood fills the line itself, and the first address cannot be given up, because the other products live on it. Against that there is only the hosting company, or a server of its own.

**Rehearsed once before the opening,** with the name of the test system: there, look at the seven points again, and back.

### 9. When something got out

ADR-0009 §9.4 asks for a plan and for one command that ends all sessions.

1. **Stop it.** `bidcad-server end-all-sessions` ends every session and every AI connection. Unsent work stays sealed in the browsers and comes back as a separate version. If that is not enough, BidCad's route is taken away; the other products run on.
2. **Keep the traces** before anything is restarted: logs, `audit_log`, the running image, the list of containers.
3. **Change the secrets** of §7, and the owner's logins if there is any doubt.
4. **Find out who is affected.** `audit_log` says what accounts did. Whoever was on the machine itself leaves no trace there: then everybody counts as affected.
5. **Tell them,** in plain words. In many places the law sets a time for this; P15.20 writes down which ones apply, before the opening.
6. **Write down** what happened, and add the test that would have found it.

Steps 1 to 4 are practised on the test system once.

### 10. The test system (S10)

| | |
|---|---|
| **Where** | On the same server under a name of its own (`test.` and BidCad's domain). It has to be reachable from the internet, because AI programs on the web connect from there |
| **Away from the others** | A slice (`bidcadtest.slice`: 1 GB, half a core), networks, a PostgreSQL and a disk file (5 GB) of its own, other secrets, no way to BidCad's real database |
| **What runs** | The same image that is delivered afterwards. Every delivery passes through here first |
| **Drawings** | Invented ones, made by us. **Never a drawing or an account of a customer,** also not "only for a moment" |
| **Sign-up** | Closed. `BIDCAD_SIGNUP` must say `open` for strangers to get in; without a value it is closed. Accounts are made with `bidcad-server account create` on the machine |
| **Mail** | Goes into a mail catcher that only we can look into. No mail to real people |
| **Payments** | The pretended provider, later the real one in its test mode |
| **Visible** | "Test system" on every page; search engines are told to stay away |
| **Cost** | None. Switched off with one command when nobody needs it |

- **Until BidCad opens, this is the only BidCad on the server.** It comes before P15.8, and with it the slice, the disk files, the route, the watcher and the delivery are tried out with nothing at stake.
- **A name below the same domain** counts as "the same site" for browsers. So a hole in the test system must not be able to press buttons in the real one. The check of `Origin` (ADR-0009 §9.2) prevents it, and cookies with `__Host-` belong to one name only. A test sends such a request from the test system.
- **The review** (P15.16) attacks this system and nothing else, and does not flood it, because the machine is shared. Tests of load run on a development computer (ADR-0009, P15.23b), never here.
- The fixed test session of ADR-0009 §10 exists only in the tests of the program, not in anything that is built for delivery. The test of the image (§4.1) looks for it.

### 11. What this asks of the program

| Piece of ADR-0009 §10 | What | Test |
|---|---|---|
| A2 | Secrets from `…_FILE`; the two secrets of §7, both accepting older values | `secrets_come_from_files`, `old_signing_secret_counts_for_a_while`, `old_journal_secret_still_opens` |
| A2 | Visitor's address only as in §2.4, otherwise 400; `BIDCAD_FRONT` | `forged_address_is_ignored` (S8), `front_header_needs_front_address` |
| A2 | The commands `check`, `migrate`, `end-all-sessions`, `account create`, `health` (the image has no other tool that could ask) | One each; `check_changes_nothing` |
| A2 | Refuses to start with an unprepared database; sign-up closed unless opened | `empty_database_is_refused`, `signup_is_closed_by_default` |
| A2 | Figures on a second port, without names, with the time of the last look from outside; number of the build in `health` | `figures_hold_no_names` |
| A2, G | 30 s to finish what is under way; closes its side of a socket when the other is gone | `closed_sockets_give_back_their_place`, against the real proxy |
| D | Mail through a service with login, encrypted or not at all; refused ones are shown to us and not tried for ever | `mail_without_encryption_is_not_sent`, `refused_mail_is_seen` |
| E | An upload waits unread for 20 s at most, then 503 with a time | `upload_does_not_wait_unread` |
| F | Parts of about 15 s each, 256 KB to 32 MB; only BidCad's own errors count | `slow_line_sends_small_parts`, `foreign_404_is_not_an_answer` |
| A2, H | Compressed files, headers and folders of §4.5; files of old builds for 30 days | `every_answer_has_the_headers`, `engine_arrives_compressed`, `old_page_still_finds_its_files` (two tabs, one of them updated) |
| L | Differences of the comparison and its last run as figures | `missed_comparison_is_seen` |
| Test system | Script of delivery and way back, with `docker/` for the server; the watcher | Verification |

### 12. To look up on the server, read only

For the orchestrator. Nothing here changes anything. The commands without `sudo` were run on a development computer first, except those for the proxy, which could only be checked for their form. **Never `docker inspect` without `--format`:** it prints the passwords of the other products. The answers go into [server-baseline.md](../architecture/server-baseline.md) **without** names, addresses or users of the other products.

```bash
# 1. System, and how limits are enforced. Needed: cgroup v2, driver systemd, memory_recursiveprot
uname -m; . /etc/os-release; echo "$PRETTY_NAME"; systemctl --version | head -1
docker version --format '{{.Server.Version}}'; docker compose version --short
docker info --format 'driver={{.CgroupDriver}} cgroup=v{{.CgroupVersion}} storage={{.Driver}} log={{.LoggingDriver}}'
grep cgroup2 /proc/mounts; cat /sys/class/dmi/id/sys_vendor

# 2. Disk
lsblk -o NAME,SIZE,TYPE,FSTYPE,MOUNTPOINTS; findmnt -no SOURCE,FSTYPE,OPTIONS /
df -hT / /var/lib/docker; df -i /; docker system df; cat /proc/pressure/io /proc/pressure/memory

# 3. The proxy: version, settings, limits
P=$(docker ps --format '{{.ID}} {{.Image}}' | awk '/traefik/{print $1; exit}')
docker exec "$P" traefik version
docker inspect "$P" --format '{{range .Args}}{{println .}}{{end}}' | grep -iE 'entrypoints|providers|challenge|caserver|accesslog|http3|forwardedheaders|timeout'
docker inspect "$P" --format '{{range .Mounts}}{{.Source}} -> {{.Destination}}{{println}}{{end}}'
docker inspect "$P" --format 'memory={{.HostConfig.Memory}} ports={{json .HostConfig.PortBindings}}'
docker exec "$P" grep 'open files' /proc/1/limits
docker inspect "$P" --format '{{range $n, $v := .NetworkSettings.Networks}}{{$n}} ipv6={{if $v.GlobalIPv6Address}}yes{{else}}no{{end}}{{println}}{{end}}'
# If its settings are in a file (the mounts above show where): only these lines of it
#   grep -iE 'entryPoints|address|trustedIPs|insecure|Timeout|provider|directory|filename|Challenge|compress|buffering|accessLog|http3' FILE

# 4. The neighbours: who has no limit, who is master of the machine, whose log grows without end
docker ps -q | xargs -r docker inspect --format '{{.Name}} memory={{.HostConfig.Memory}} privileged={{.HostConfig.Privileged}} net={{.HostConfig.NetworkMode}} log={{index .HostConfig.LogConfig.Config "max-size"}} {{range .Mounts}}{{if eq .Source "/var/run/docker.sock"}}DOCKER-SOCKET{{end}}{{end}}'
getent group docker sudo | cut -d: -f1,4

# 5. Network: IPv6, open ports, firewall
ip -br addr show scope global; ss -Hltn | awk '{print $4}' | sort -u
docker network ls -q | xargs -r docker network inspect --format '{{.Name}} ipv6={{.EnableIPv6}} internal={{.Internal}} members={{len .Containers}}'
sudo -n iptables -S DOCKER-USER; sudo -n ufw status

# 6. Ways out for mail (587 is needed, 25 only for a mail server of our own)
for p in 25 465 587; do timeout 5 bash -c "</dev/tcp/smtp.gmail.com/$p" 2>/dev/null && echo "$p open" || echo "$p closed"; done

# 7. Clock, updates, and whether memory ever ran out
timedatectl show -p NTPSynchronized; uptime -s; ls /var/run/reboot-required 2>/dev/null; cat /etc/apt/apt.conf.d/20auto-upgrades
sudo -n journalctl -k --since -30d | grep -ci 'out of memory'
```

| Answer | If it is not so |
|---|---|
| cgroup v2 with driver `systemd` | §3.1 has to be written differently |
| The proxy has its own memory limit | It must be able to hold 3,700 more connections; about 0.1 MB each is assumed and is measured on the test system |
| `forwardedheaders.insecure`, or `trustedips` with foreign addresses | Point 6 fails for all products. To be taken out on the visit of §2.1 |
| `compress` or `buffering` for the whole entry point | It would apply to BidCad too and has to move to the products that want it |
| Certificates by the TLS challenge | It does not work through a service in front (§8). Then the HTTP or DNS one for BidCad |

**Not to be seen on the machine, but in the account at the hosting company** (or to be asked there): what it does against floods and whether it switches addresses off; how much traffic is included; the price of a second IPv4 address; whether it takes pictures of the whole machine by itself and where these lie; and who has access to that account.

### 13. What the owner has to provide

Only what is really needed before the first customer. Prices looked up on 2026-12-24.

| What | What for | Usual cost |
|---|---|---|
| **The four answers of §0** | Without them it does not begin | – |
| ~~A domain~~ Not now (R-97) | Until there is one, BidCad gets a name made from the address of the server (`nip.io`), like the other products there, with the same free certificates. **All those names count as one site for a browser:** cookies carry `__Host-`, and a request is accepted only from our exact address, never because it comes from the "same site". Mail is sent from an address the company has. When the domain comes, it is one setting; sign-ins and AI connections made with the old name are made again | Nothing |
| **An account for the DNS** of that domain, with a second factor | The entries for address and mail, and the switch of §8 | Free |
| **Access to the company's mail service** for whoever sets it up, and a mailbox `help@` that somebody reads | Confirmations, recovery, notices | Nothing, or one more mailbox: from 7 US dollars a month |
| **An account at a payment provider** in the name of the Florida company, with its tax number and its bank account | Without it nobody can pay | No fixed cost, a part of each payment. See below |
| **Two people** with a telephone | Alarms | Free |
| ~~A lawyer~~ The texts are ours (R-98) | P15.20 writes terms, privacy, the agreement on customer data, licences and the times of §9 | Nothing |
| ~~A security review from outside~~ It is ours (R-98) | P15.16, ADR-0009 §9.4: by reviewers who built none of it | Nothing |

**What a payment of 249 dollars costs,** as an idea; which provider it will be is decided in P15.11 by the list of ADR-0009 §7:

| Way | Fee | Who takes care of taxes in other states and countries |
|---|---|---|
| Card payment with subscriptions (Stripe: 2.9 % + 30 ¢, and 0.7 %) | 9.26 | **We do** |
| The same, and Stripe sells in our place (another 3.5 %) | 17.98 | They do |
| Paddle sells in our place (5 % + 50 ¢) | 12.95 | They do |

Foreign cards cost a little more with some of them.

**Not needed:** a second server, a paid monitoring, a mail-sending service, a store for images, a network for delivering files, Redis, bought certificates. **So nothing runs every month** until there is a domain (about one dollar); of each payment the provider keeps its part.

**Paying less to the provider** (R-97), for P15.11 to compare: by bank account inside the United States it is 0.8 % and never more than 5 dollars (about 2 on 249 and 5 on 2,490, where a card costs over 70). So paying from a bank account is offered first for the quarter and the year. And whether we start each renewal ourselves and save the fee for subscriptions.

## Alternatives considered

| Question | Rejected | Why |
|---|---|---|
| §2 Proxy | BidCad does its own encryption, and the proxy only passes the bytes on unread | The holes of §2.1 that read requests would no longer reach BidCad, and nobody at the proxy could read along. But BidCad would need its own certificates and another way to learn the visitor's address, there is no limit per name at this level, and an old proxy can still be brought down. It stays the way out if the proxy cannot be updated |
| §2 Proxy | A second proxy only for BidCad | Ports 80 and 443 exist once per address. It would stand behind the first and add nothing |
| §2 Route | Labels on the container | They disappear with it, and a restart looks like "not found" (§2.3) |
| §2 Timeouts | Raise the 60 s for the whole entry point | It is the protection of all products against slow senders. Small parts solve it without touching them |
| §2 Address | A secret header from the proxy instead of a fixed address | Works too, but a secret would lie in the settings of a proxy that others look after |
| §3 Share | Limits on each container only | They do not protect BidCad from the others, and nothing holds the sum of 1.5 cores |
| §3 Disk | Quotas of the file system | For the main disk of a running machine they need a restart from outside, or another file system |
| §3 Disk | Only measure and alarm | A neighbour who fills the disk at night stops BidCad, and the other way round |
| §3 Disk | A disk bought at the hosting company | Clean, but a running cost. Good as soon as 40 GB are not enough |
| §3 Program | A service of the system instead of an image | See §0. Its share would be the same |
| §4 Build | A build service and a store for images | One more company that can put a program on our server, and more parts, for a delivery now and then |
| §4 Build | Building on the server | Takes the processor from all products, and needs source and tools there |
| §4 Switch | Two programs at once, no gap | §4.2. It comes with the second process of ADR-0009 §8.3, when it is needed |
| §4 Structure | Scripts that take a change back | Rarely tried and dangerous at the very moment they are needed. Adding first makes them unnecessary |
| §5 Alarms | Prometheus, Grafana, an alarm system of our own | Memory and care. And one that runs on the same machine is silent when the machine is |
| §5 Alarms | Only a service that looks in from outside | It sees that BidCad is down, but not that the disk is filling up |
| §13 Domain | A name below the company's domain, for nothing | For browsers BidCad would be "the same site" as the company's other pages, and a hole there would come closer to our customers. And the DNS of all products would have to move for the switch of §8 |
| §6 Mail | A paid sending service | Not needed for so few mails, and one more company that reads the links of recovery |
| §7 Secrets | A program for keeping secrets | One more thing to run, and its own secret would lie in a file again |
| §8 Attack | The service in front all the time | ADR-0009 §8.4: it could read everything |
| §8 Attack | A tunnel of that service instead of a second address | Free too, but a program of theirs would run on our machine all the time, and it goes out through the first address: switched off with it |
| §10 Test system | On a rented machine | Cleaner, but a running cost, and the proxy and the share could not be tried where they will be used. Costs money, so not taken (R-97) |

## Consequences

**What stops being true in earlier documents**

| Document | No longer true |
|---|---|
| `plan.md` §3.4 and P12.4 | Another proxy (Caddy) with its own certificates, which also sets the headers; "for services only" as soon as the owner says yes to the image |
| ADR-0002 §7 | "Later by the production proxy": the program sends the headers itself (§4.5) |
| ADR-0006 §1, D-07 | "BidCad's own apps are never containerised": still true for development, no longer for the server, after the same yes |
| ADR-0009 §1 and piece D | "By plain SMTP from our own server": by plain SMTP through the company's mail service (§6) |
| ADR-0009 §8.4 | The engine weighs 5.1 MB compressed, not 3.3 |
| ADR-0009 §5.5, §8.6 | Uploads do not wait unread for as long as it takes, but 20 s, and then in the browser |
| Skill `axum-backend` §3 | Secrets as values of environment variables: as files |

**Good**

- BidCad and the other products cannot take memory, processor or disk from each other beyond the share, and it is the system that says so, not a promise of the program.
- A delivery and its way back lose nothing, by four rules that a test can check.
- Running costs of 1 to 8 dollars a month until somebody pays.
- The switch against an attack is there without anybody reading along before it is needed.

**The price**

- It begins with an update of a proxy that belongs to others.
- Each delivery is a short gap. Whoever opens BidCad for the first time at that moment sees the bare error page of the proxy.
- 40 GB of the disk are gone for the others from the first day, used or not.
- Two companies outside learn that BidCad exists and when it is down. Nothing more.
- Rule 3 and rule 4 of §4.3 make some changes take two deliveries.
- Somebody has to keep the proxy up to date for as long as BidCad lives.
- **One machine, one disk, no copy outside.** Nothing here changes that (R-95). A dead disk is the end of all drawings and accounts.

## Verification

On the test system, before anything real is there. Each is done once by hand and then belongs to the script of the delivery or to the watcher.

| What | How we know |
|---|---|
| **Seven points** | The trials behind §2.2 again, against the real proxy, through the public name: sockets, stream, 32 MB, forged addresses, the four spellings of the name, closed sockets |
| **The others are safe from BidCad** | The program is made to take memory and processor without end: only BidCad's containers suffer, the watcher reports, and the figures of the other products do not move |
| **BidCad is safe from the others** | The same from a trial container outside the slice, small enough for the machine and agreed beforehand: BidCad's answers stay below 1 s |
| **Disk** | `files.img` is filled to the end: the database goes on, drawing goes on, the last 10 % behave as ADR-0009 §3.6 says. A disk that is not there: nothing starts, alarm, no new empty database |
| **Restart of the machine** | Only together with whoever runs the others. Everything comes back by itself and in the right order |
| **Delivery** | With a scripted person who draws, an AI that calls and an upload under way: every confirmed command is there afterwards. Then the same on the way back, and with a new version that fails on purpose at each step |
| **Old pages** | A tab from two deliveries ago opens the render, whose file it never fetched before, and saves |
| **Alarms** | Each is set off once on purpose and arrives on both telephones. Then the watcher is stopped, a check is deleted, and the look from outside is paused: each is noticed by the other two |
| **Mail** | §6: inbox, and three times `pass`, at each of the large mail companies |
| **Secrets** | Each is changed once. `docker inspect`, logs and the image contain none of them |
| **Attack** | The switch is rehearsed there and back. While it is on, the first address does not answer for BidCad |
| **Leak** | Steps 1 to 4 of §9 |

## References

Looked up on 2026-12-24.

- **Proxy:** [supported versions](https://github.com/traefik/traefik/blob/master/docs/content/deprecation/releases.md), [published holes](https://github.com/traefik/traefik/security/advisories), among them [CVE-2026-71324](https://github.com/traefik/traefik/security/advisories/GHSA-3ccp-42pg-hgv6), [CVE-2026-29054](https://github.com/traefik/traefik/security/advisories/GHSA-92mv-8f8w-wq52), [CVE-2026-27141](https://github.com/traefik/traefik/security/advisories/GHSA-4hjq-9h5c-252j), [CVE-2026-88009](https://github.com/traefik/traefik/security/advisories/GHSA-f52w-8j3h-j724), those of `compress` ([1](https://github.com/traefik/traefik/security/advisories/GHSA-x5pf-cqh3-2gv8), [2](https://github.com/traefik/traefik/security/advisories/GHSA-3rh5-223h-cpwr), [3](https://github.com/traefik/traefik/security/advisories/GHSA-jh7r-pf92-7jp8)); [entry points, `readTimeout` 60 s](https://github.com/traefik/traefik/blob/v3.5/docs/content/routing/entrypoints.md), [how forwarded headers are treated](https://github.com/traefik/traefik/blob/v3.5/pkg/middlewares/forwardedheaders/forwarded_header.go), [`inFlightReq`](https://github.com/traefik/traefik/blob/v3.5/docs/content/middlewares/http/inflightreq.md), [file provider](https://doc.traefik.io/traefik/providers/file/), [certificates, renewal 30 days before](https://github.com/traefik/traefik/blob/v3.5/docs/content/https/acme.md), [notes on changes](https://github.com/traefik/traefik/blob/v3.8/docs/content/migrate/v3.md)
- **Own trials:** Traefik 3.5.6 and 3.8.3 (checksums compared), one small server and one client in Node 24, over HTTP/1.1 and HTTP/2, on a development computer; the slices with Docker 29.1.3 and systemd 255
- **Certificates:** [64 days from 10 February 2027](https://letsencrypt.org/2026/10/07/64-day-certs.html), [45 days in 2028](https://letsencrypt.org/2025/12/02/from-90-to-45.html), [no more warnings by mail](https://letsencrypt.org/2025/06/26/expiration-notification-service-has-ended/)
- **Share:** [memory protection and limits (`cgroup-v2`)](https://docs.kernel.org/admin-guide/cgroup-v2.html), [systemd, resource control](https://man7.org/linux/man-pages/man5/systemd.resource-control.5.html), [mounts, `nofail` and `x-systemd.before`](https://man7.org/linux/man-pages/man5/systemd.mount.5.html), [slices in Docker](https://docs.docker.com/reference/cli/dockerd/), [limits of containers](https://docs.docker.com/engine/containers/resource_constraints/), [settings in compose, `create_host_path`](https://github.com/compose-spec/compose-spec/blob/main/container_spec.md), [forcing to the disk through a file (`loop.c`)](https://github.com/torvalds/linux/blob/master/drivers/block/loop.c), [size of logs](https://docs.docker.com/engine/logging/drivers/local/)
- **Address over IPv6 in Docker:** [networks with IPv6](https://docs.docker.com/engine/daemon/ipv6/), [report of the same address for all](https://community.traefik.io/t/x-real-ip-wrong-for-ipv6-but-not-ipv4/14815)
- **PostgreSQL 18:** [checksums on by default](https://www.postgresql.org/docs/18/app-initdb.html), [memory and `temp_file_limit`](https://www.postgresql.org/docs/18/runtime-config-resource.html), [image and its folders](https://github.com/docker-library/docs/blob/master/postgres/content.md), [supported versions](https://www.postgresql.org/support/versioning/)
- **Alarms:** Healthchecks.io [prices](https://healthchecks.io/pricing/), [answers and `/fail`](https://healthchecks.io/docs/http_api/), [reports and reminders](https://healthchecks.io/docs/configuring_notifications/), [Telegram](https://healthchecks.io/integrations/telegram); UptimeRobot [prices](https://uptimerobot.com/pricing/), [terms: business use allowed](https://uptimerobot.com/terms/)
- **Mail:** [what Google asks of every sender, and shared addresses](https://support.google.com/a/answer/81126), [passing on through Google Workspace](https://knowledge.workspace.google.com/admin/gmail/advanced/route-outgoing-smtp-relay-messages-through-google), [its prices](https://workspace.google.com/pricing), [Microsoft 365: sending with password ends](https://techcommunity.microsoft.com/blog/exchange/updated-exchange-online-smtp-auth-basic-authentication-deprecation-timeline/4489835)
- **Attack:** [an example of what a hosting company filters](https://www.hetzner.com/unternehmen/ddos-schutz), Cloudflare: ["DNS only" and "proxied"](https://developers.cloudflare.com/dns/proxy-status/), [life of an entry](https://developers.cloudflare.com/dns/manage-dns-records/reference/ttl/), [name servers elsewhere only on dearer plans](https://developers.cloudflare.com/dns/zone-setups/partial-setup/), [protection on every plan](https://developers.cloudflare.com/ddos-protection/about/), [IPv6](https://developers.cloudflare.com/network/ipv6-compatibility/) (whether an address of IPv6 alone is enough is not said there), [timeouts](https://developers.cloudflare.com/fundamentals/reference/connection-limits/)
- **Costs:** [domain at cost](https://www.cloudflare.com/application-services/products/registrar/buy-com-domains) (the exact figure of 10 to 11 dollars is from [a price list](https://domainoffer.net/tld/com/cloudflare)), [Stripe](https://stripe.com/pricing), [Stripe sells in our place](https://stripe.com/managed-payments/pricing), [Paddle](https://www.paddle.com/pricing), security reviews: price lists of sellers, so with care ([1](https://www.blazeinfosec.com/post/how-much-does-penetration-testing-cost/), [2](https://www.getastra.com/blog/penetration-testing/cost/))
