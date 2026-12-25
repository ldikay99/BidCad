# Development setup

BidCad runs natively on localhost. Docker is used only for backing services (PostgreSQL and a dev mail catcher); the web app, the server and the CLI are never containerised during development.

## Prerequisites

Versions installed on the reference machine (use these or newer stable releases):

| Tool | Version | Notes |
|---|---|---|
| Rust | 1.99.1 | with the `wasm32-unknown-unknown` target; run `source ~/.cargo/env` if `cargo` is not on `PATH` |
| wasm-bindgen CLI | 0.2.129 | must match the `wasm-bindgen` crate version exactly |
| wasm-opt (binaryen) | 133 | installed in `~/.local/bin` |
| Node.js | 24.21 | |
| pnpm | 12.15 | |
| Docker + Compose v2 | 29.1 | services only |
| shellcheck, curl, psql, iproute2 (`ss`) | any recent | used by the scripts and for manual checks |

Also useful: `cargo-nextest`, `cargo-deny`, `cargo-audit`, `cargo-machete`.

## Ports

Every port binds `127.0.0.1` only. The block was verified free on the reference machine, where other projects occupy many common ports.

| Purpose | Port | `.env` variable |
|---|---|---|
| Web dev server (Vite) | 47310 | `BIDCAD_WEB_PORT` |
| Web preview / Playwright web server | 47311 | `BIDCAD_PREVIEW_PORT` |
| API server (Axum) | 47320 | `BIDCAD_API_PORT` |
| PostgreSQL (container port 5432) | 47332 | `BIDCAD_PG_PORT` |
| Dev SMTP, Mailpit (container port 1025) | 47325 | `BIDCAD_SMTP_PORT` |
| Dev mail UI, Mailpit (container port 8025) | 47326 | `BIDCAD_MAIL_UI_PORT` |

`bash scripts/dev.sh ports` checks every port. A port is fine when it is free or held by BidCad itself; otherwise the owner (process or container) is printed and the command exits with status 1.

## Configuration

`.env` is created from `.env.example` the first time `scripts/dev.sh` runs. It is gitignored and holds development values only (never reuse them outside localhost). Its database password is drawn at that moment and stands nowhere else; `docker compose` refuses to start without one. A database volume keeps the password it was made with: after deleting `.env`, put the old one back or run `scripts/dev.sh services reset --yes`, which empties the database. Notable entries:

- `DATABASE_URL=postgres://bidcad:<drawn>@127.0.0.1:47332/bidcad`
- `BIDCAD_STORAGE_DIR=$HOME/.local/share/bidcad/storage`: the filesystem blob store used by the server in development. It lives on the Linux filesystem; a literal `$HOME` is expanded by `scripts/dev.sh`.
- `RUST_LOG=info`

If you change a port in `.env`, change `DATABASE_URL` accordingly.

## Running

Always invoke scripts as `bash scripts/<name>.sh` (the checkout lives on an NTFS disk, so exec bits are not reliable).

### Services (PostgreSQL 18 + Mailpit)

```bash
bash scripts/dev.sh services up        # start and wait until both containers are healthy
bash scripts/dev.sh services status
bash scripts/dev.sh services logs [--follow] [postgres|mailpit]
bash scripts/dev.sh services down      # remove containers and network, keep the database volume
bash scripts/dev.sh services reset --yes   # down -v (deletes the database volume), then up
```

The compose project is named `bidcad` (`docker/compose.yaml`). Every container, volume (`bidcad-pgdata`) and network (`bidcad-net`) carries the label `com.bidcad.project=bidcad`; the restart policy is `no`, so nothing comes back after a reboot. Image tags are pinned together with their digests.

Connect with `psql "$(sed -n 's/^DATABASE_URL=//p' .env)"`. Outgoing mail sent to `127.0.0.1:47325` shows up in the Mailpit UI at <http://127.0.0.1:47326>.

### Server and web

```bash
bash scripts/dev.sh server   # cargo run -p bidcad-server on 127.0.0.1:47320 (foreground)
bash scripts/dev.sh web      # pnpm --filter web dev on 127.0.0.1:47310 (foreground)
```

Each prints "not present yet" while `apps/server` or `apps/web` does not exist. The server binary and all Cargo output go to `$HOME/.cache/bidcad/targets/dev`.

### Everything in the background

```bash
bash scripts/dev.sh all                    # ports -> services up -> server + web in the background
bash scripts/dev.sh stop                   # stop what `all` started, verify the ports are free
bash scripts/dev.sh stop --with-services   # also bring the services down
```

`all` records the process group leaders in `$HOME/.cache/bidcad/work/dev/pids` and writes logs to `$HOME/.cache/bidcad/logs/dev-server.log` and `dev-web.log`. `stop` signals only the process groups in that ledger.

## Cleanup

```bash
bash scripts/cleanup.sh --check            # read-only leak report (processes, zombies, labelled containers, temp files)
bash scripts/cleanup.sh --agent <task-id>  # end of a task: own processes, work and target dirs, test artifacts
bash scripts/cleanup.sh --gate             # after a gate run; also runs `dev.sh stop` when its ledger exists
bash scripts/cleanup.sh --deep             # orchestrator only, when no agent is running
```

Cleanup only ever removes Docker resources labelled `com.bidcad.project=bidcad`. Never run an unfiltered `docker system prune`: other projects share this Docker daemon. To remove the stack by hand:

```bash
docker compose -p bidcad -f docker/compose.yaml --env-file .env down -v --remove-orphans
docker ps -a --filter label=com.bidcad.project=bidcad     # must print nothing
```

## NTFS note

The repository lives on an NTFS (`fuseblk`) disk. Build outputs must go to the Linux filesystem:

```bash
export CARGO_TARGET_DIR="$HOME/.cache/bidcad/targets/<task-id-or-main>"
```

Do not rely on exec bits or symlinks in the checkout, and keep `git config core.fileMode false`. Delete your private target directory when a task is finished.

## Fast builds on the NTFS data disk

The repository lives on an NTFS disk, which is slow for many small files. Everything generated is kept on the Linux filesystem:

- Rust: `CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/<task>` (scripts set it).
- JavaScript: pnpm's global virtual store (`enableGlobalVirtualStore: true` in `pnpm-workspace.yaml`). Package files live in `~/.local/share/pnpm/store`; each checkout's `node_modules` only contains links, so `pnpm install` takes about a second once the store is warm.
- The store directory is outside the checkout, so the Vite and Vitest configs add it to `server.fs.allow`.
