# ADR-0006: Local runtime, services and ports

- **Status:** Accepted
- **Date:** 2026-10-22
- **Related:** [REGLAS.md](../../REGLAS.md) R-15, R-22, R-23, R-30; D-02, D-07, D-08, D-09 · [plan.md](../../plan.md) §3.4, §9, P0.7, P12.4 · [ADR-0002](0002-engine-worker-and-offscreen-canvas.md)

## Context

- The product is tested locally first; there is no hosting of any kind yet (R-30). The project itself is not dockerized yet; Docker is used only for the services the project needs (R-22, D-07).
- BidCad runs on `localhost` and its ports were chosen after checking what is free, because other projects run on this machine (R-23, D-08). Many of their containers run here, so at most three specialist agents work in parallel (D-09), and every resource BidCad creates is labelled and cleaned up (R-15, D-02).
- Checked on 2026-10-22 with `ss -ltn`: none of 47310, 47311, 47320, 47325, 47326, 47332 is in use; other listeners include 3000, 4000, 5199, 5433-5441, 6380, 8080-8099, 11434, 54321-58080.
- The kernel's ephemeral port range on this machine is 32768-60999 (`net.ipv4.ip_local_port_range`, the Linux default) and `net.ipv4.ip_local_reserved_ports` is empty. The BidCad block lies inside that range. Kernel documentation: reserved ports "will not be used by automatic port assignments (e.g. when calling `connect()` or `bind()` with port number 0)".
- WebGPU and `navigator.storage` (persistent storage for the journal) are available only in secure contexts. `http://localhost` and `127.0.0.0/8` are potentially trustworthy origins; MDN notes that the `https:` requirement of the `Secure` cookie attribute is ignored when the cookie is set by `localhost`.
- What P0.7 delivered on `main` (files `docker/compose.yaml`, `.env.example`, `scripts/dev.sh`, `docs/dev-setup.md`): a compose project `bidcad` with `postgres:18.7-alpine` and `axllent/mailpit:v1.31.6`, both pinned by tag and digest, labelled `com.bidcad.project=bidcad`, restart policy `no`, read-only root filesystems with `tmpfs`, health checks, a named volume `bidcad-pgdata` and network `bidcad-net`; `scripts/dev.sh` with `ports`, `services up|down|status|logs|reset`, `server`, `web`, `all` and `stop`.

## Decision

### 1. What runs where

| Component | How it runs | Address |
|---|---|---|
| Web dev server (Vite) | native, `bash scripts/dev.sh web` | `127.0.0.1:47310` |
| Web preview and Playwright web server | native (`vite preview`) | `127.0.0.1:47311` |
| API server (`bidcad-server`, Axum) | native, `bash scripts/dev.sh server` | `127.0.0.1:47320` |
| PostgreSQL 18 | Docker service `postgres` (container port 5432) | `127.0.0.1:47332` |
| Dev SMTP (Mailpit) | Docker service `mailpit` (container port 1025) | `127.0.0.1:47325` |
| Dev mail UI (Mailpit) | Docker service `mailpit` (container port 8025) | `127.0.0.1:47326` |

- Every listener binds `127.0.0.1` only. Ports come from `.env` (`BIDCAD_*_PORT`), created from `.env.example`; scripts never pick a port silently.
- BidCad's own apps (web, server, CLI) are never containerised in this phase: no Dockerfiles, images or containers for them. Production artefacts (plan P12.4) are native release builds; anything that would publish a BidCad container image waits until the owner asks.
- Mail in development goes only to Mailpit (MIT licence, actively released), so no real email leaves the machine.

### 2. One origin in the browser
- The browser always uses **`http://localhost:47310`** (dev) or **`http://localhost:47311`** (preview and end-to-end), not the IP literal: `localhost` is a secure context and the `Secure` cookie exemption applies to it. The servers still bind `127.0.0.1`; browsers resolve `localhost` to loopback.
- The Vite servers proxy `/api`, `/ws` and `/mcp` to `127.0.0.1:47320`, so the app, the API and the collaboration socket share one origin. Session cookies stay same-origin and `SameSite=Lax`, the cross-origin isolation headers of [ADR-0002](0002-engine-worker-and-offscreen-canvas.md) cover everything, and the server's public URL for `Origin` checks is the browser origin.
- The same single-origin layout is what a later host install reproduces behind a reverse proxy (plan §3.4); nothing in the app depends on the development ports.

### 3. Port discipline
- `bash scripts/dev.sh ports` runs before anything starts: a port is acceptable when free or held by BidCad itself (a labelled container or a process in the dev ledger); otherwise the owner is printed and the command fails. Nothing falls back to another port.
- Because the block is inside the ephemeral range, an outgoing loopback connection can occasionally hold one of these ports as its source port, and a listener bind then fails until that connection closes. The pre-flight check reports it; the permanent fix is a machine setting outside the repository that only the owner can apply: `net.ipv4.ip_local_reserved_ports = 47310-47332` (for example in a file under `/etc/sysctl.d/`). Agents never change kernel settings.
- Parallel agents never start or stop the shared services stack (project `bidcad`). Integration-test databases are separate, labelled, per-task stacks with random host ports and `tmpfs` data, removed at the end of the task (plan §9). They need a test definition without fixed container or volume names, because the shared services pin `container_name` and the volume name.

### 4. Data and cleanup
- The database lives in the named volume `bidcad-pgdata`; `services down` keeps it, `services reset --yes` deletes it. Blob storage in development is a directory on the Linux filesystem (`BIDCAD_STORAGE_DIR`, default under `$HOME/.local/share/bidcad/storage`), never on the NTFS data disk.
- Build outputs go to `$HOME/.cache/bidcad/targets/<task>`; logs and the process ledger to `$HOME/.cache/bidcad/`. `scripts/cleanup.sh` removes only what carries the BidCad label or lives under those paths.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Dockerize the web app and server now (full compose stack) | Forbidden by R-22 until the owner asks; native runs also give faster rebuilds and debugging. |
| Default framework ports (5173, 4173, 3000, 5432, 1025, 8025) | Defaults are what other projects reach for first; on this machine 3000 is already taken and other projects listen next to the usual defaults (4000, 5199, 5433-5441, 6380, 8080-8099, 54321-58080). |
| A block outside the ephemeral range (below 32768) | That is where framework and service defaults cluster and where most of the other projects here already listen; the chosen block was verified free and is easy to recognise. The ephemeral-range risk is handled by the pre-flight check and the optional reserved-ports setting. |
| Binding `0.0.0.0` | Exposes development services to the network. |
| Browser origin `http://127.0.0.1:47310` | Also a secure context, but the `Secure` cookie exemption documented by MDN names `localhost`; using `localhost` keeps cookie behaviour identical to production. |
| Separate browser origins for web and API with CORS | Cookies, CSRF checks and cross-origin isolation become harder; one origin through the proxy matches production. |
| MailHog as mail catcher | Its repository has had no push since 2024-02-13 (GitHub API, checked 2026-10-22). |
| A local PostgreSQL installed on the host | Shares state with other projects on this machine and cannot be cleaned up by label. |

## Consequences

- One command (`bash scripts/dev.sh all`) brings up services, server and web on fixed, documented ports; `stop` releases them and verifies the ports are free.
- A port conflict is a loud failure with the owner's name, never a silent move to another port.
- Moving to PostgreSQL 19 (release candidate at the time of writing) is a dedicated dependency change that needs a dump and restore of `bidcad-pgdata` ([ADR-0001](0001-technology-stack.md)).
- When the owner asks for hosting, a new ADR covers the reverse proxy, TLS and images; this one stays the development baseline.

## Verification

- `bash scripts/dev.sh ports` prints no conflict on a clean machine and fails with the owner's name when a port is taken.
- `bash scripts/dev.sh services up` reaches healthy containers; `docker ps --filter label=com.bidcad.project=bidcad` lists exactly the two services; `stop --with-services` leaves no labelled container and frees every port.
- End-to-end tests run against `http://localhost:47311` with `crossOriginIsolated === true`, sign-in cookies working, and API and WebSocket calls going through the same origin.
- `bash scripts/cleanup.sh --check` reports no leaks after a full dev cycle.

## References

- [REGLAS.md](../../REGLAS.md) R-22, R-23, R-30; D-07, D-08, D-09.
- On `main` after P0.7: `docker/compose.yaml`, `.env.example`, `scripts/dev.sh`, `docs/dev-setup.md`.
- Linux kernel documentation, `ip_local_port_range` and `ip_local_reserved_ports`: `https://docs.kernel.org/networking/ip-sysctl.html`.
- MDN: Secure Contexts (potentially trustworthy origins); `Set-Cookie` (`Secure` attribute and `localhost`).
- Mailpit README (default SMTP port 1025, web UI port 8025; MIT): `https://github.com/axllent/mailpit`; latest release v1.31.6 (2026-10-15) per the GitHub API on 2026-10-22.
- PostgreSQL versions feed (18.7 current since 2026-12) and Docker Hub tags (`18-alpine`, `19rc1-alpine`), checked 2026-10-22.
