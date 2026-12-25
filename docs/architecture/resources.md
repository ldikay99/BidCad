# Resources: the customer's computer works, our server keeps and coordinates

Approved by the owner on 2026-12-24. Measured starting point: [server-baseline.md](server-baseline.md). Goal: a hundred people drawing, rendering and using their AI at once do not bring the server down.

## Who provides what

| The customer's computer | Our server |
|---|---|
| 2D, 3D, renders, videos, exports, reading PDF, thumbnails, compressing what is saved; by hand and by MCP alike. DWG too, if P15.14a proves it | Accounts, places, payments, keeping drawings, passing the messages of an AI |

- **What was chosen is what comes out (R-94):** format, size, quality and frame rate are exact on every computer. It may take longer; progress is shown. A picture that does not fit in memory is made in parts and joined.
- Cameras, lights, animations and settings are kept in the project, so a render or a film can be repeated from any computer. The finished file stays on the customer's computer.
- A render or export under way counts as activity for the logout after 12 hours (R-82).
- An automatic test fails when the server gains a render, a 3D step or an export.

## History

- The last **1,000 steps** of every drawing, one by one, also after closing it or changing computers.
- Before those: **a version every 200 steps, never deleted.** Not one per day: an AI can make 1,000 steps in a short time.
- One call of an AI, however large, is one step and is undone as a whole.

## Saving little

- **Compressed:** the whole drawing once, then only what changed, in blocks of steps. First figures (zstd, level 3): the garden house in 3D takes 0.76 MB of 4.8; 300 more lines take 10 KB. Six own drawings take 0.13 to 8 MB. No size per person is promised until it is measured.
- **Indexed:** by account, drawing and number of step. Recent steps live in the database, older ones in compressed files behind the object storage interface.
- **Not vectorised for now.** Vectors do not save space; they serve to search by meaning. Names, dates and texts come first.

## The share of BidCad on the server

- To start: 3 GB of memory, 1.5 cores, 40 GB of disk, its own database. Values in configuration, corrected by the simulation.
- **Saving never stops for lack of space.** The alarm sounds at 60 %.
- **A continuous copy outside that machine is planned, not done now** (R-95, design in ADR-0009 §8.7). Until then a dead disk costs what was on it.
- No rate limit on MCP (R-87): messages pass through and are not kept.

## Growing: the measure decides, not a date

| Sign | What is done | Who decides |
|---|---|---|
| Disk at 60 % of the share | Old versions move to object storage outside, which is added then | the owner, with the figures |
| Memory or processor at 70 % for long, or slow answers | A server of its own: a move, and it costs money | the owner, with the figures |
| A second server | Something shared between both, such as Redis | with that step |

## Order of work

1. BidCad keeps what was chosen (P15.24).
2. Measure small and huge drawings with real steps (P15.23a).
3. Saving by steps, compression, indexes (P15.5a, P15.2, P15.5b, P15.5c).
4. Simulate 100, 500 and 1,000 people against the real server program on a development computer (P15.23b). That gives the use per person. The limit of the real machine needs a short test there, with the owner's permission.
5. Shares and alarms (P15.19), and the simulation again before opening.
