<p align="center"><img src="apps/web/public/brand/icon-192.png" width="88" alt=""></p>
<h1 align="center">BidCad</h1>
<p align="center"><b>Draw the plan. Walk through the building. Hand over the set.</b><br>
A complete CAD program for plans and 3D that runs in the browser, with nothing to install for the people who use it.</p>

<p align="center"><img src="docs/media/builds-itself.webp" width="100%" alt="A floor plan is drawn in light, its walls rise, the furniture comes down and the roof closes"></p>
<p align="center"><i>One plan, one click: the plan becomes a house, and the house becomes a film. Made in BidCad from start to end.</i></p>

<p align="center">
<a href="#from-a-plan-to-a-building">Plan to 3D</a> ·
<a href="#a-real-drawing-program">2D</a> ·
<a href="#pictures-and-films">Pictures and films</a> ·
<a href="#a-pdf-becomes-a-plan-again">PDF to plan</a> ·
<a href="#your-own-ai-can-draw-too">Your AI</a> ·
<a href="#where-we-are">Where we are</a> ·
<a href="#install-it">Install it</a>
</p>

---

## Why BidCad

| | |
|---|---|
| **One program instead of four** | Plans, 3D model, realistic pictures and films come from the same drawing. Nothing is exported from one program and repaired in the next. |
| **Change the plan, the building follows** | Move a wall in 2D and it moves in 3D, beside it, while you look. What you added by hand stays. |
| **It opens in the browser** | Windows, Mac or Linux. After the first visit it also works without internet. |
| **Your computer does the work** | Drawings, pictures and films are made on your own machine. |
| **Work with the AI you already have** | Connect it and ask in your own words. It uses the same commands as you, and what it did can be undone. |

## From a plan to a building

<img src="docs/media/split.webp" width="100%" alt="The plan and the 3D view side by side">

BidCad reads walls, doors, windows, rooms, stairs and furniture in a floor plan and builds the model: storeys, roofs, lamps, garden and pool included. What it is not sure about, it asks.

- **Move, turn and size anything** with arrows and rings: furniture, lights, even the camera.
- **Walk inside** with keys, mouse or a click on the floor. Doors open, walls stop you.
- **Schedules** of doors, windows, rooms and materials, counted from the model.

## A real drawing program

<img src="docs/media/plan.webp" width="100%" alt="A furnished floor plan with its layers">

- **More than 500 commands,** by menu, tool, shortcut or the command line, with object snaps, tracking and exact input.
- **Layers, blocks, attributes, dimensions, tables, hatches, constraints and sheets,** the way drafting offices work.
- **Prints to scale** as PDF, and exports to DXF, SVG and PNG.
- **Your work is protected:** if the browser closes in the middle of a drawing, BidCad offers it back.

## Pictures and films

<img src="docs/media/living.webp" width="100%" alt="Living room rendered in BidCad">

<img src="docs/media/terrace.webp" width="100%" alt="Terrace and pool rendered in BidCad">

<img src="docs/media/flight.webp" width="100%" alt="A camera flight from the garden into the house">

Realistic light, materials with wear and water, day, evening and night, all with BidCad's own renderer. Horizontal, vertical, square or paper size.

<img src="docs/media/timeline.webp" width="100%" alt="The animation timeline with the way of the camera">

- **A film editor inside:** keys, curves, shots and a player. Export at 24, 30 or 60 images a second.
- **Or just ask:** choose a flight, a tour of every room or the building that builds itself, and BidCad plans the camera.
- **Watch the whole film:** [the house that builds itself, 30 seconds](docs/media/house-builds-itself.mp4).

## A PDF becomes a plan again

<img src="docs/media/pdf.webp" width="100%" alt="The sheets of a PDF, with the floor plan chosen for conversion">

Open a PDF set, look through its sheets, mark the ones you need, and get lines, texts and layers you can edit, at the right scale. From there it is one step to 3D.

## Your own AI can draw too

BidCad speaks **MCP**, the open standard that AI programs use to work with others. Use the AI you like and pay for already; BidCad adds none and charges for none.

> *"Make the living room 50 cm longer, put the sofa facing the garden, and give me a picture at sunset."*

It can draw, change the building, check it for mistakes, and make pictures, films and sheets. How: [3D with an AI](docs/3d-with-ai.md).

## Files

| | Opens | Saves |
|---|---|---|
| Plans | DXF, PDF | DXF, PDF, SVG, PNG |
| 3D | GLB, OBJ, STL | GLB, OBJ, STL, Blender package |
| Pictures and films | | PNG, JPEG, WebP, MP4 |

DWG in the browser is being tested with real drawings and comes next.

## Where we are

BidCad is in development and not on sale yet.

| Ready today | Being built | Next |
|---|---|---|
| 2D drawing, sheets and prints | DWG in the browser | Payments |
| 3D from a plan, walking, handles | Accounts, one place at a time | Load tests and the last security review |
| Pictures, films, animation | Drawings kept on the server, with their history | Opening to the public |
| PDF to editable plan | Companies with roles and seats | |
| AI on your own computer by MCP | AI connected over the internet | |
| | Pipes, ducts and wiring in 3D from the plan | |

**One plan with everything in it, per person:** USD 249 a month, USD 690 a quarter or USD 2,490 a year. Companies pay the same for each seat. No smaller editions, nothing held back.

---

## Install it

*This part is for whoever runs BidCad from this repository. Customers will only open a web address.*

**Everything is in one file, written so that a person or an AI can follow it step by step: [docs/install.md](docs/install.md).** In short:

| You need | Version |
|---|---|
| Rust, with the target `wasm32-unknown-unknown` | 1.99.1 (chosen by `rust-toolchain.toml`) |
| wasm-bindgen CLI | 0.2.129, exactly |
| Binaryen (`wasm-opt`) | 133 |
| Node.js | 24 or newer |
| pnpm | 12.15 |
| Docker with Compose | only for the server and its database |

```bash
pnpm install          # libraries of the page
cargo xtask wasm      # the engine, compiled for the browser
pnpm dev              # http://127.0.0.1:47310
```

| To read | |
|---|---|
| [docs/install.md](docs/install.md) | Install, start, check that it works, and what to do when it does not |
| [docs/dev-setup.md](docs/dev-setup.md) | Ports, server, database, cleaning up |
| [docs/architecture](docs/architecture/README.md) | How BidCad is built, with diagrams |
| [docs/3d-with-ai.md](docs/3d-with-ai.md) | Connecting an AI |
| [docs/pdf-plans.md](docs/pdf-plans.md) | From PDF to plan |

---

<p align="center">BidCad is a product of BizzGrowth. All rights reserved. This is private software, not open source.</p>
