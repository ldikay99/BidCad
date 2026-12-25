# What a history takes

Measured for [ADR-0009](../adr/0009-web-accounts-sessions-and-ai.md) §3.6, December 2026. Every figure says what it rests on:

| Mark | Meaning |
|---|---|
| **R** | Records and whole versions in **format 1** of P15.5a (`8f23c40e`), the one that is kept for ever |
| **D** | Today's DXF text and today's command records. The time or size will be another with the new format |
| **E** | Worked out from measured figures, not measured |

The sessions are **scripts, not recordings of people**. They say how large things are, not how much people draw.

## Values for `history.json`

```json
{ "steps_kept": 1000, "mark_every_steps": 200,
  "rows_mib_per_drawing": 4, "rows_mib_per_account": 8,
  "support_every_marks": 5, "whole_every_supports": 10, "whole_above_percent": 50,
  "whole_only_above_mb": 100, "zstd_level": 9 }
```

| Value | Why |
|---|---|
| `zstd_level` 9 | Level 19 saves 10 to 30 % more and takes 5 to 100 times as long (1 to 6 s for 2.5 MB). Level 3 takes up to 34 % more room, mostly about 10 %, and saves less than 0.1 s in a small drawing |
| `support_every_marks` 5 | One mark in five is a support, so one every 1,000 steps. Smallest in the long sessions; 2 is up to 15 % smaller in short ones |
| `whole_every_supports` 10 | One support in ten is whole, so one every 10,000 steps. 5 was 8 % smaller in a small drawing with 20,000 steps. In a huge one, each whole version costs as much as 20 to 70 differences, so 10 is safer there (E) |
| `whole_above_percent` 50 | Kept. It works: the house by hand, which grows fast, started again by itself four times in 4,000 steps |
| `rows_mib_per_account` | **8 instead of 64.** With 64, about 150 accounts at the limit fill the 10 GB. 8 is still eight drawings with 199 large calls of an AI each, so ordinary work never meets it. Packing earlier costs nobody anything |

**Packing library:** `zstd-safe` 8.5.0 (zstd 1.6.0, BSD-3-Clause, on the list of ADR-0003). As a module of its own it has 412 KB, 119 KB compressed. The gzip that browsers have built in costs nothing but takes no reference, so it cannot make differences; the browser used here has no zstd built in at all. The pure Rust one that was tried (`structured-zstd` 0.5.0) has 893 KB, 227 KB compressed. It needs a C compiler (clang) when it is built.

**Writing a huge version is not felt any more** (R, in a browser, processor at a load of 19). The DXF snapshot of today holds the engine up for 4 to 6 s in one go (D). Format 1 is written in slices between which the person goes on drawing:


| | House by hand | City | Square |
|---|---:|---:|---:|
| Starting it, at step 200 | 1 to 2 ms | 1 ms | 1 to 8 ms |
| All slices of 32 KB together | 23 to 30 ms | 181 to 198 ms | 348 to 696 ms |
| Usual slice | 0.4 ms | 0.3 ms | 0.3 to 0.4 ms |
| Longest slice | 3 to 7 ms | 13 to 21 ms | 22 to 65 ms |
| Slices above 8 ms | none | 2 of 445 | 3 to 21 of 498 |
| Packing the difference, level 9 | 0.05 s | 0.3 s | 0.6 to 1.7 s |
| Memory for packing | 26 MB | 75 MB | 85 MB |

- **The engine writes it in the same worker, a few slices for each frame.** Nobody waits for it, not even an AI: the state at step 200 is only a pointer to the drawing. The few long slices are single objects or tables, which are never cut, and cost a frame or a few once in 200 steps.
- A second engine in another worker is not needed. It would open the version before and the steps first, and need the memory twice.
- **Packing goes into a small worker of its own**, which ends afterwards and gives its memory back.

## How large a drawing with its history is

R, level 9 and the values above. "Steps" are the last 1,000, packed. Up to 199 of them lie in the database instead.

| Session | Steps made | Objects | Version now, alone | Marks | Steps | **Together** |
|---|---:|---:|---:|---:|---:|---:|
| Small: a house by hand | 1,000 | not counted | 42 KB | 75 KB | 53 KB | **0.13 MB** |
| The same, going on | 4,000 | 3,789 | 163 KB | 560 KB | 53 KB | **0.6 MB** |
| AI, large calls: furnished 3D house | 400 | 6,196 | 131 KB | 137 KB | 125 KB | **0.3 MB** |
| AI, small calls | 10,000 | 8,337 | 109 KB | 493 KB | 19 KB | **0.5 MB** |
| Normal: a 3D house with garden, edited | 4,000 | 5,476 | 173 KB | 659 KB | 30 KB | **0.7 MB** |
| The same, edited for long | 20,000 | 9,463 | 383 KB | 4.0 MB | 29 KB | **4.0 MB** |
| Huge: a city | 1,000 | 14,152 | 0.8 MB | 0.9 MB | 37 KB | **1.0 MB** |
| Huge: a square in 3D | 1,000 | 19,890 | 0.9 MB | 1.0 MB | 36 KB | **1.0 MB** |
| Worst: up to a third of the sheet moved each time | 1,000 | 2,421 | 203 KB | 1.2 MB | 0.3 MB | **1.5 MB** |

- A huge drawing after 20,000 steps would have about 7 MB (E).
- **What grows for good is one mark per 200 steps.** Against the version just before, it takes 8 to 12 KB for ordinary edits, 46 KB for large calls of an AI and 108 KB when everything moves. With the supports and the whole versions counted in, a mark takes 10 to 40 KB on average in the small and normal drawings.
- Only 1 of the 1,000 steps of the worst session has more than 256 KiB and brings a version of its own. Another 50 have 50 KB and more: a fill with an outline of thousands of points moves with them, and the points that do not come out exact are written out.

**Per person, with 30 drawings: 4 to 120 MB**, about 18 MB if all are like the house by hand with 4,000 steps. This rests on the 30 drawings and on 1,000 to 20,000 steps in each, which are **assumptions, not measured**. The plans, pictures and PDFs people bring along are not in it and can be far more. **It is no promise.**

For the 30 GB of files: 1,000 people like the middle one have 18 GB. The alarm at 60 % sounds just there. At 120 MB each it would be full with 250 people.

## Records

R. Bytes per step, the body alone:

| Session | Plain, mean | Plain, 95 % are below | Packed one by one | Packed in 200, zstd 9 | gzip instead |
|---|---:|---:|---:|---:|---:|
| House by hand | 364 | 749 | 214 | 53 | 57 |
| AI, large calls | 4,612 | 9,130 | 955 | 428 | 543 |
| AI, small calls | 340 | 544 | 193 | 19 | 26 |
| Edits, small and huge drawings | 177 to 230 | 338 to 378 | 144 to 163 | 29 to 37 | 31 to 39 |
| Large moves | 5,819 | 91,352 | 471 | 321 | 504 |

- **Blocks of 200 are right.** 50 take 10 to 55 % more, 1,000 save 0 to 18 % and would keep five times as many rows waiting.
- With these sizes the 200 steps always came before the 4 MiB (largest block 1.5 MB, of large moves).
- Records as commands were smaller only for an AI with large calls (1.3 KB instead of 4.6 KB) and for large moves (1.0 KB instead of 5.8 KB).

## Whole versions

Last version, compressed:

| Format | House by hand | AI house | City |
|---|---:|---:|---:|
| DXF text, gzip (D) | 224 KB | 527 KB | 2.2 MB |
| DXF text, zstd 9 (D) | 203 KB | 397 KB | 1.8 MB |
| DXF binary, zstd 9 (D) | 184 KB | 397 KB | 1.9 MB |
| **P15.5a, zstd 9 (R)** | **163 KB** | **131 KB** | **0.8 MB** |

- **Binary DXF brings nothing** once it is packed. The format of P15.5a is smaller than everything else and exact. A packed-by-column format would not pay.
- **Differences only work when the numbers of objects stay.** The DXF writer numbers tables after the last object, so one new object changes the owner in all others: 49 KB instead of 12 for 200 steps in a small drawing, 191 instead of 26 in a huge one (D). P15.5a does not do that, and must not start to.

## Opening

D, in a browser on the development computer with a graphics card, from "the engine is there" to "drawn". Middle of three runs (`city` 500 back and `square`: slower of two). **Other work was running (load 15 on 8 cores), so these are upper figures.** The network is not in it.

| | Small (house by hand) | Huge (`city`) | Huge (`square`) |
|---|---:|---:|---:|
| Bytes loaded, as gzip | 0.2 MB | 2.2 MB | 2.3 MB |
| Last state, version alone | 0.8 s | 13.9 s | 9.0 s |
| Last state, 199 steps after its version | 1.4 s | 11.4 s | – |
| 500 steps back and 100 steps on | 1.5 s | 15.2 s | – |
| Oldest one measured | 0.4 s | – | – |
| of it: reading | 0.2 to 0.5 s | 2.2 to 3.5 s | 2.0 s |
| of it: the picture | 0.1 to 0.3 s | 7.4 to 11.5 s | 6.6 s |
| Memory of the engine | 4 to 16 MB | 107 MB | 134 MB |

- **An old state opens as fast as the last one.** What takes long in a huge drawing is the picture, not the history.
- **Format 1 opens a version faster than DXF** (R, in a browser): 0.2 s for the house by hand, 0.6 to 0.7 s for the city, 1.0 to 2.3 s for the square, all with the check of the digest. The table above will be shorter by what is saved at reading.
- 200 steps take 0.04 to 0.7 s, and 1 s if they are large moves (R, outside the browser; a first run of 17 s, while the whole machine stalled, was repeated twice and is left out). All ten states tried came back **equal to the byte**, one of them after 1,000 steps.
- Unpacking takes 0.01 s (small) and 0.03 to 0.13 s (huge) (R).

## The database

PostgreSQL 18 in a container with 1 GB of memory and 0.75 processors, in the table shape of the ADR with row security. 1,000 people with 30 drawings each and 100 waiting rows in each (0 to 199, so 100 on average) are **3 million rows**.

| Rows | Body, mean | On disk, with indexes | 3 million rows |
|---|---:|---:|---:|
| House by hand | 361 | 633 | **1.9 GB** |
| Only large calls of an AI | 3,883 | 1,665 | **5.0 GB** |

The bytes of a row are R, measured with 300,000 and 180,000 rows (637 and 1,666; 633 and 1,665 with twice as many before); the totals are E. Three million rows of nearly the same size (372 bytes, assumed records) were really loaded and took 1.85 GB, 279 MB of it indexes. 300,000 versions take 0.2 GB more.

- **10 GB hold the rows of 1,000 people**, also if all of them only had large calls of an AI, and nearly if all drawings had 199 rows waiting at once. Up to 2 GB for the write-ahead log come on top, as it was set here.
- **The limits alone do not promise it.** 1,000 accounts with 64 MiB each would be 67 GB, with 8 MiB they are 8 GB of bodies and up to 15 GB on disk. That is what the alarm at 60 % is for.
- **No partitions.** No figure asks for them: rows are found by the index, and tidying up after packing takes 76 s for 3 million rows.
- **Packing the body of each row in the browser is not worth it:** a quarter less room, and the server would have to unpack what somebody sent before it packs the block. PostgreSQL packs large ones by itself.
- **What an account has waiting must be kept as a running number**, not added up: adding takes up to 1.3 s when the rows are not in memory.

| Time, with other work running (load 6 to 20) | |
|---|---:|
| All waiting rows of a drawing | 6 to 37 ms; 16 to 250 ms with large calls of an AI |
| List of its versions | 0.5 ms |
| Saving, 8 at once, 1 step each | 18 to 123 ms, 64 to 446 a second |
| Saving, 8 at once, 20 steps each | 22 to 246 ms, 32 to 369 a second |
| Taking the rows of one drawing away | 1 ms to 1.6 s |

Saving waits for the disk, which others used too. The times are to be measured again on the real machine (P15.23b).

## Traffic

E, from the sizes above and assumed habits.

| Who | Assumed | Sent |
|---|---|---:|
| A person drawing | 8 steps a minute, each saved by itself, about 1 KB of head and HTTP around it | about 10 KB a minute |
| AI, small calls, as fast as ADR-0009 lets it (17 a second) | A call and its answer have about 0.8 KB and pass the server twice | about 2 MB a minute |
| Pictures for the AI | 0.5 MB for one of 960 x 540 (measured); as text a third more; in and out again | 1.4 MB for each |

**Pictures are what counts.** Four a minute are 5.5 MB a minute, as much as a person sends in nine hours. They pass through and are not kept.

## Repeating it

```text
bash scripts/history/run.sh OUT                  # everything
bash scripts/history/run.sh OUT figures          # one part: sessions, figures, browser, database
```

The head of the script lists what it needs. Sizes do not depend on the load of the machine, times do.

| Session | Stands for |
|---|---|
| `hand` | A person: lines, outlines, doors, dimensions, texts, moves, corrections, undo |
| `ai-few` | An AI that builds a furnished 3D house with calls of many parts |
| `ai-many` | An AI that draws with thousands of small calls |
| `edits` | Small changes all over a drawing that is there already |
| `moves` | Up to a third of the sheet is moved each time |

`crates/wasm/examples/history.rs` makes them. It still writes a stand-in for the records, because format 1 is not on main yet. When it is, the example takes its records and versions from the engine, and `BIDCAD_HISTORY_AS=whole` measures them. The figures marked R were made that way.
