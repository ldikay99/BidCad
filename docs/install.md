# Install BidCad from this repository

One file for a person and for an AI: every step says what to type and how to see that it worked. Do them in order
and go on only when the check is right. Customers do not need any of this; they open a web address.

**In short:** four tools, then `pnpm install`, `cargo xtask wasm`, `pnpm dev`, and BidCad is at
<http://127.0.0.1:47310>.

## What the computer needs

| | |
|---|---|
| System | Linux or macOS. On Windows, use WSL with Ubuntu |
| Memory | 16 GB. With 8 GB, compile the engine with `CARGO_BUILD_JOBS=2` |
| Free disk | 15 GB |
| Browser | A current Chrome, Edge, Firefox or Safari. A graphics card helps the 3D view and is not required |

## 1. Tools

| Tool | Version | Why |
|---|---|---|
| [Rust](https://rustup.rs) | 1.99.1 | The engine. `rustup` reads `rust-toolchain.toml` and fetches the version and the browser target by itself |
| wasm-bindgen CLI | 0.2.129, **exactly** | Joins the engine and the page. Another version is refused |
| [Binaryen](https://github.com/WebAssembly/binaryen/releases/tag/version_133) (`wasm-opt`) | 133 | Makes the engine small and fast |
| [Node.js](https://nodejs.org) | 24 or newer | The page |
| pnpm | 12.15 | Its libraries |
| A C compiler | any | `build-essential` on Ubuntu, `xcode-select --install` on macOS |

```bash
# Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# wasm-bindgen
cargo install wasm-bindgen-cli --version 0.2.129 --locked

# pnpm, with Node.js in place
npm install --global pnpm@12.15.0
```

Binaryen: download the archive for your system from the address in the table, and put `bin/wasm-opt` (on macOS also
`lib/libbinaryen.dylib`, beside `bin`) where the terminal finds it, for example under `~/.local`. On macOS
`brew install binaryen` works as well.

**Check:**

```bash
rustc --version          # rustc 1.99.1, typed inside the repository
wasm-bindgen --version   # wasm-bindgen 0.2.129
wasm-opt --version       # wasm-opt version 133 or newer
node --version           # v24 or newer
pnpm --version           # 12.15.0
```

## 2. The source code

```bash
git clone <address of the repository> BidCad
cd BidCad
pnpm install
```

**Check:** `pnpm install` ends without an error and `node_modules` is there.

## 3. The engine

The compiled engine is not in the repository; it is made once, and again after every update.

```bash
cargo xtask wasm
```

This is the long step: it compiles the whole CAD program and makes it small. Only to look at the page, `cargo xtask wasm --dev`
is quicker, but that engine is larger and slower: not for real work.

**Check:** `ls packages/engine-client/wasm` shows four files that end in `_bg.wasm`.

## 4. Start it

```bash
pnpm dev
```

**Check:** <http://127.0.0.1:47310> shows BidCad. Type `line`, click two points and press Enter: a line is there. *File >
Open* opens a drawing; three samples are on the start page.

That is all for drawing, 3D, pictures, films and PDF. Everything runs on this computer, without account and without server.

### As it goes to customers

```bash
pnpm build
pnpm --filter web preview    # the finished page
```

## 5. If you want more

| | |
|---|---|
| **The terminal program,** for files, pictures and films without a browser | `cargo build --release -p bidcad-cli`, then `target/release/bidcad-cli --help` |
| **An AI that draws** | [3D with an AI](3d-with-ai.md): the AI starts `bidcad-cli mcp` |
| **The server and its database.** In development; the page does not need them yet | Docker with Compose, then [Development setup](dev-setup.md) |

## After an update

```bash
git pull
pnpm install
cargo xtask wasm
```

Then load the page again. If you skip the engine, the page and the engine may not fit together.

## When something does not work

| You see | Do this |
|---|---|
| `the wasm-bindgen CLI is … but Cargo.lock pins …` | Install the version it names: `cargo install wasm-bindgen-cli --version … --locked --force` |
| `wasm-opt` not found | It is not in a folder of `PATH`. Check with `which wasm-opt` |
| The computer stops answering while compiling | `CARGO_BUILD_JOBS=2 BINARYEN_CORES=2 cargo xtask wasm` |
| The page says that the engine could not start | Step 3 was not done, or not after an update. Do it, then load the page again |
| Port 47310 is taken | `BIDCAD_WEB_PORT=47399 pnpm dev`, and use that address |
| The 3D view is slow | Look whether hardware acceleration is on in the settings of the browser |
| The repository lies on an external or Windows disk and compiling is slow | `export CARGO_TARGET_DIR="$HOME/.cache/bidcad/targets/main"` before step 3 |

## For an AI that installs it

- Run the check of each step and compare. Do not go on after one that fails.
- Never change a version in a lock file to get past an error; install the version it asks for.
- Do not use `sudo` unless the person agrees.
- `pnpm dev` keeps running. Start it in the background and ask `http://127.0.0.1:47310` for an answer of 200.
- To work on the code, read next: `REGLAS.md` (the rules of the owner, they stand above everything), `plan.md`,
  `TAREAS.md` and [the architecture](architecture/README.md).
