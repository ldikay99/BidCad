# Resources: the customer's computer works, our server keeps and coordinates

Approved by the owner on 2026-12-24 and brought in line with [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md), accepted the same day. Measured starting point: [server-baseline.md](server-baseline.md). Goal: a hundred people drawing, rendering and using their AI at once do not bring the server down.

## Who provides what

| The customer's computer | Our server |
|---|---|
| 2D, 3D, renders, videos, exports, reading PDF, thumbnails, compressing what is saved; by hand and by MCP alike. DWG too, if P15.14a proves it | Accounts, places, payments, keeping drawings, passing the messages of an AI |

- **What was chosen is what comes out (R-94):** format, size, quality and frame rate are exact on every computer. It may take longer; progress is shown. A picture that does not fit in memory is made in parts and joined.
- Cameras, lights, animations and settings are kept in the project, so a render or a film can be repeated from any computer. The finished file stays on the customer's computer.
- A render or export under way counts as activity for the logout after 12 hours (R-82) if it began within 12 hours after the person's last touch, whoever started it. One that is under way at the end always finishes, and its file is kept.
- An automatic test fails when the server gains a render, a 3D step or an export.

## History

- The last **1,000 steps** of every drawing, one by one, also after closing it or changing computers.
- Before those: **a version every 200 steps, never deleted.** Not one per day: an AI can make 1,000 steps in a short time.
- One call of an AI, however large, is one step and is undone as a whole. A group that a person opened is one step too, but each command in it is saved at once.
- What is saved is the **result** of a step, not the command. Opening a drawing runs nothing, and old versions of BidCad are not needed for it. Every form in which something was ever saved stays readable for ever.
- Whoever may open a drawing may download it. What they get is a DXF file, also after they stopped paying (R-81).
- A version that somebody gave a name stays as long as the drawing.
- A deleted drawing stays **30 days in the bin**. After that nobody can bring it back, and its bytes are deleted up to 30 days later.

## Saving little

- **Compressed:** the whole drawing once, then only what changed, in blocks of steps. **Sizes: to be measured (P15.23a).** The first figures came from DXF files, which is no longer how a drawing is saved. No size per person is promised until then.
- **Indexed:** by account, drawing and number of step. Recent steps live in the database, older ones in compressed files in our own file store (R-96). They move there at every 200th step, and earlier when a drawing has 4 MiB of them or an account 8 MiB, so nobody fills the database. The server then only packs earlier; nobody is stopped.
- **"Saved" means that it is on the disk**, not only in memory. Nothing is removed before what takes its place is there and was compared.
- **Not vectorised for now.** Vectors do not save space; they serve to search by meaning. Names, dates and texts come first.

## The share of BidCad on the server

- To start: 3 GB of memory, 1.5 cores, 40 GB of disk, its own database. Values in configuration, corrected by the simulation.
- **Saving does not stop for lack of space, and nobody has a quota.** The alarm sounds at 60 %, and an account that grows by more than 1 GB in an hour is reported at once. One guard remains: the last 10 % are not given to the account that filled most of the rest. Its work waits in its browser until we have looked; everybody else saves on.
- **There is no copy outside that machine for now** (R-95, planned as P15.19b, design in ADR-0009 §8.7). The database is copied each day on the same machine, which is only against mistakes of our own ([ADR-0011 §4.6](../adr/0011-hosting.md#46-the-daily-copy-of-the-database)). If the disk dies, everything of everybody is lost: drawings, history, accounts and who has paid. Nothing in the first version counts on a copy.
- No rate limit on MCP (R-87): messages pass through and are not kept. At most 256 calls of one account and 2,000 of all are open at the same moment. That protects the memory of the server and is not a limit of speed.

## Growing: the measure decides, not a date

| Sign | What is done | Who decides |
|---|---|---|
| Disk at 60 % of the share | More room: a larger share or disk, or old versions move to a storage outside, which would be built then (P15.19b) | the owner, with the figures |
| Memory or processor at 70 % for long, or slow answers | A server of its own: a move, and it costs money | the owner, with the figures |
| A second server | Both talk through the notifications of the database we have (`LISTEN/NOTIFY`) and pass calls on directly. A store in memory comes in only if that is measured as the limit (ADR-0009 §8.3) | with that step |

## Order of work

1. BidCad keeps what was chosen (P15.24).
2. Measure small and huge drawings with real steps (P15.23a).
3. Saving by steps, compression, indexes (P15.5a, P15.2, P15.5b, P15.5c).
4. Simulate 100, 500 and 1,000 people against the real server program on a development computer (P15.23b). That gives the use per person. The limit of the real machine needs a short test there, with the owner's permission.
5. Shares and alarms (P15.19), and the simulation again before opening.
