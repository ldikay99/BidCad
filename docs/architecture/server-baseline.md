# The server BidCad will start on: what is free (measured 2026-12-24)

Read-only look at the company's server. It is shared with the company's other products; nothing was changed. The other servers in the owner's SSH configuration are not ours to use.

| | Total | In use | Free |
|---|---|---|---|
| Processor | 4 cores | 15 to 19 % on average over 8 days; busiest ten minutes 43 % | about 2 cores that can be counted on |
| Memory | 15.6 GB | 6.5 GB | 9.1 GB; lowest in 8 days 7.5 GB |
| Disk | 193 GB | 67 GB | 127 GB |
| Swap | 4 GB | 0.15 GB | 3.9 GB |

- 49 containers run. Their memory limits add up to 43 GB, and 6 have no limit: if several grow at once, the memory that is free today is gone.
- Up to 15 % of the processor time is taken by other customers of the hosting company ("steal"). It cannot be controlled.
- About 14 GB are old images and could be given back; that is for whoever runs those products to decide.
- One reverse proxy already serves ports 80 and 443. BidCad goes behind it.

## What follows for BidCad

1. **The customer's computer does the work (R-90):** drawing in 2D and 3D, renders, videos, exports, reading PDF and DWG, thumbnails, and every command of an AI, whether it comes by MCP or by hand.
2. **The server only** checks who somebody is, keeps drawings and their history, passes the orders of an AI to the open tab, and answers payments.
3. **Disk is what runs out first, not processor or memory.** 100 people with 1 GB each would fill the free disk almost completely. The large history of R-82 needs compaction, a measured size per person, and a place for files outside this disk.
4. **BidCad gets a fixed share** (memory, processor, connections) so that it cannot take down the other products, nor they BidCad.
5. **One machine for everything is a risk:** when it stops, all customers stop.
