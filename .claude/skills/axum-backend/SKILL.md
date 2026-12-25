---
name: axum-backend
description: Use when writing or reviewing the Rust server — apps/server (binary) or crates/server-core (domain services): routes, sqlx queries and migrations, accounts, sessions, companies, permissions, row-level security, saving and history, payments, the relay for AIs, blob storage, OpenAPI, error handling, observability, or server integration tests.
---

# BidCad Axum backend

Authority, in this order: `REGLAS.md` (R-61 to R-95), **`docs/adr/0009-web-accounts-sessions-and-ai.md`** (accepted; the design: read the sections of your piece in full before writing, and in its §10 what your piece owns and which of the points S1 to S20 it does), `plan.md` phase 15. This skill says *how* we write the server; the record says *what* it does. Where they differ, the record wins. All text English.

> **Not true any more** (older texts, agent definitions and `plan.md` §5.7 to §5.9 may still say it): "no login, no accounts, no cookies" (R-33), identity from a host (`HostContextProvider`, signed proxy headers, `BIDCAD_HOST_MODE`), UUID version 7, equal files shared between customers, engine work, conversion, plot or thumbnails on the server, records that hold commands to be run again, engine builds kept for old records, a copy outside the machine (R-95: not now).

## 0. Three rules before anything else

1. **No engine on the server (R-90).** `apps/server` and `crates/server-core` depend on `crates/web-protocol` and on **no other crate of ours**, not even through a third one. `crates/mcp` and `crates/protocol` carry the engine with them: never use them here. The tools for AIs come from the file `crates/mcp/web-tools.json`. The server stores, orders and relays bytes; it never reads a drawing. Of a record it reads the head, never the body.
2. **The hard promises are in the database**, not in a route: one live session, one pen, both walls, nothing late, nothing twice. A route that forgets a check must not be able to do harm.
3. **BidCad has a fixed share of a shared machine** (ADR-0009 §8.6): 3 GB of memory, of which the program works in 0.7 and never gets more than 1; 1.5 cores, 40 GB of disk, 26 connections. Stream everything, bound everything, let the sender wait. **Every line, ceiling and turn is shared out by account**, so that nobody can take the room of the others.

## 1. Pinned stack

| Concern | Crate / version |
|---|---|
| HTTP | `axum 0.8.9`, `tokio 1.54`, `tower-http 0.7` (trace, compression, limit, timeout, request-id, set-header) |
| DB | PostgreSQL **18**, `sqlx 0.9` (`postgres`, `runtime-tokio`, `tls-rustls`, `uuid`, `time`, `migrate`) — compile-time checked `query!`/`query_as!` |
| Files | `FileStore`, a trait of our own in `server-core/src/blobs` (folder first, S3-compatible later): written beside its place, forced to the disk, renamed, folder forced too. Not the library `object_store` (it pulls in an unmaintained one). Never a path of the disk elsewhere |
| API contract | `utoipa 6` + `utoipa-axum` → OpenAPI 3.1 → `packages/api-client` |
| Errors | `thiserror 2`; wire format RFC 9457 `application/problem+json` |
| Secrets | `hmac` 0.13, `sha2` 0.11, `subtle` 2.6. Argon2id, P-256 verification, SMTP and `zstd`: latest stable when the task starts, with the reason in the report (`dependency-hygiene`) |
| IDs / time | `uuid` **v4** (v7 shows when something was made), `time` 0.3 |
| Observability | `tracing`, `tracing-subscriber` (JSON), OpenTelemetry OTLP |
| MCP | `rmcp` 3.17.0 (P15.8; mounted at `/mcp`) |
| Tests | `cargo-nextest`, `insta`, `proptest` |

Layering: `crates/server-core` is **L6** and the only place with domain logic; no HTTP types in it. `apps/server` has routes, socket, `/mcp`, configuration and jobs. Nothing below L5 may depend on `axum`, `tokio` or `sqlx`. Never add `unsafe`; production code has no `unwrap/expect/panic!/unreachable!/todo!/unimplemented!` (crate-level `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]`; tests may `#![allow]` them).

## 2. Layout

```
apps/server/
  Cargo.toml  .sqlx/                              # offline query data, committed
  src/{main,config,openapi,ws,mcp,oauth}.rs       # one process
  src/routes/{auth,place,drawings,company,payments,ai,assets,health}.rs
  src/middleware/{request_id,security_headers}.rs
  tests/isolation/<area>.rs                       # one row per operation, message and tool (section 8)
crates/server-core/
  permissions.json  prices.json  history.json
  migrations/NNNN_name.sql                        # schema `bidcad`, forward-only
  migrations/NNNN_<area>_rules.sql                # the few `security definer` functions, one file per area, nowhere else
  src/{db,tenant,permissions,once,problem}/       # Access, TenantTx, DrawingRef, once(key, …)
  src/{accounts,mail,places,drawings,blobs,history,companies,connect,memberships}/
  src/{clock,ids}.rs                              # Clock trait for tests
crates/web-protocol/                              # socket messages and API types, depends on nothing of ours
```
Routes are thin: extract `Access` → call a `server-core` service → map to a DTO. Services take a `TenantTx` and plain values and return `Result<T, CoreError>`.

## 3. Config (environment only)

- Every setting comes from env vars prefixed `BIDCAD_`: `DATABASE_URL_APP`, `DATABASE_URL_AUTH`, `LISTEN_ADDR`, `PUBLIC_URL` (for `Origin`, `Host` and links), `TRUSTED_PROXY` (the only address whose header with the visitor's address is believed), `STORAGE_URL`, `SECRET` (at least 32 bytes), `SMTP_URL`, `IDLE_HOURS` (12), `NEW_BROWSER_HOURS` (24), `PAYMENT_GRACE_DAYS` (7), `SEAT_DAYS` (30), `DISK_GB` (40), `NOTICE_GB` (from when on high use is told to us), `OTLP_ENDPOINT`, `LOG`.
- No config files, no secrets in the repo; `.env.example` documents names with dummy values only. `Config::from_env()` returns `Result<Config, ConfigError>` listing **all** missing/invalid vars at once; secrets implement `Debug` as `"<redacted>"` (newtype `Secret<String>`).
- Parse once in `main`, pass `Arc<Config>` inside `AppState`; never read `std::env` elsewhere (clippy `disallowed-methods` in `clippy.toml`).
- **At start the server refuses to run** when a value is outside its sensible range (`steps_kept: 100` by a slip would delete history for good), when a database role owns tables, is a superuser, has `BYPASSRLS` or is a member of `bidcad_rules`, or when `permissions.json` and the table `drawing_rights` differ.

## 4. Router

```rust
#[derive(Clone)]
pub struct AppState {
    pub app: AppPool,                                  // role bidcad_app: content, only through TenantTx
    pub auth: AuthPool,                                // role bidcad_auth: accounts, sessions, companies, payments
    pub store: Arc<dyn FileStore>,
    pub presence: Arc<dyn Presence>, pub bus: Arc<dyn Bus>,   // in memory now; two small traits so that a second process is easy
    pub cfg: Arc<Config>, pub clock: Arc<dyn Clock>,
}
```

- Routes are registered **only** through `utoipa_axum::routes!`; `cargo xtask layers` refuses `.route(` elsewhere and `sqlx::query` outside the storage modules.
- Layers, outside in: request id, trace, `CatchPanicLayer`, timeout 30 s (not for `/ws/place`, `/mcp`, uploads), body limit 1 MiB by default, compression, security headers.
- Notes for axum 0.8: path params use `/{id}` (not `/:id`); `Option<T>` extractors need `OptionalFromRequestParts`; body extractor last.
- **Uploads** come in parts of at most 32 MB, streamed into `FileStore` while hashing, never collected in memory. Bytes alone change nothing; `finish_upload` decides (ADR-0009 §3.3).
- **Security headers** on every response: `Strict-Transport-Security`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Permissions-Policy`, a content security policy without inline scripts (`wasm-unsafe-eval` only) and with `frame-ancestors 'none'`, COOP `same-origin` + COEP `require-corp`. One exception: the page that asks "Allow {AI}?" has COOP `unsafe-none` (ADR-0009 §5.2). No cross-origin headers anywhere.
- **Rate limits protect people, and only there** (R-87): login, recovery, sign-up, mails. Never on `/mcp`: calls of one account run one after the other, and whoever is too fast waits unread. The ceiling of calls open at once (256 of one account, 2,000 of all, then 503 with `Retry-After: 1` for the account with the most) protects memory and is not a limit of speed.

## 5. Error model: RFC 9457 problem+json

One error enum per layer with `thiserror`; one conversion to the wire format in `apps/server`.

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("resource not found")] NotFound,
    #[error("not logged in at this place")] Unauthenticated,
    #[error("permission denied")] Forbidden,
    #[error("validation failed")] Validation(Vec<FieldError>),
    #[error("conflict: {0}")] Conflict(&'static str),
    #[error("payload too large")] TooLarge,
    #[error("rate limited")] RateLimited { retry_after_secs: u64 },
    #[error("storage failure")] Storage(#[from] FileStoreError),
    #[error("database failure")] Db(#[from] sqlx::Error),
    #[error("internal error")] Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

#[derive(Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")] pub type_: String,     // "https://<host>/problems/validation"
    pub title: String, pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")] pub detail: Option<String>,
    pub instance: String,                             // request id
    #[serde(skip_serializing_if = "Vec::is_empty")] pub errors: Vec<FieldError>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, problem) = self.to_problem();
        let mut r = (status, Json(problem)).into_response();
        r.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/problem+json"));
        r
    }
}
```
Rules:
- Never leak internals: `Db`, `Storage`, `Internal` become `500` with `title: "Internal Server Error"`, the real cause logged with the request id (`tracing::error!(error = %e, request_id = %id)`). Unique-violation `23505` → `409`; FK violation `23503` → `409`/`422`; `RowNotFound` → `404` only if the service maps it deliberately.
- A resource the caller may not look at is indistinguishable from a missing one: `404`, never `403`, same body, same path through the code. That includes a colleague's drawing in the same company. `403` only for something the caller may see but not do.
- `401` has three types the client acts on: `place_ended` (another place took over, logged out), `prove_again` (pass expired or another network: the page makes a proof and repeats the request by itself), `log_in`. Everything else stays generic; log the reason with the request id. `Retry-After` header on 429 and 503.
- `409` with "what is open now" when the state the person was shown has changed; `422 key_reused` for an `Idempotency-Key` with another content.
- Every problem `type` URI is documented in `docs/api.md`; the OpenAPI declares `Problem` as the default error response of every operation.
- A panic layer (`CatchPanicLayer`) turns handler panics into the generic 500 problem (native build is `panic=unwind`), logs the panic payload + request id, and increments a metric. The process stays alive.

## 6. Database (sqlx 0.9, PostgreSQL 18)

- **Compile-time checked queries**: `sqlx::query!`/`query_as!`/`query_scalar!` with literal SQL. No string-built SQL; dynamic filters use `QueryBuilder` with `push_bind` only.
- **Offline mode**: `SQLX_OFFLINE=true` in the gate; `.sqlx/` is committed. After changing any query or migration run (against the dev Postgres, scoped): `cargo sqlx prepare --workspace -- --all-targets` and commit the diff. A stale `.sqlx` fails compilation in offline mode — that is the signal.
- **Migrations**: `crates/server-core/migrations/NNNN_name.sql`, never edited after merge; fix forward. `BIDCAD_AUTO_MIGRATE=true` runs them at start in development only; production runs `bidcad-server migrate` as a separate step. They run on an empty database in tests and stay compatible with the previous version of the program (expand → migrate → contract).
- **Conventions**: `id uuid primary key default gen_random_uuid()`, `created_at timestamptz not null default now()`, FKs with explicit `on delete`, `check` constraints, an index for every FK and every list or filter path. All tables in the schema `bidcad`. Every table that belongs to a workspace has `tenant_id`, row security **enabled and forced**, and only composite foreign keys `(tenant_id, …)`, because foreign keys ignore row security.
- **Roles**: `bidcad_owner` (migrations), `bidcad_app` (reads content, makes and renames drawings; **no right to insert records, versions or files**), `bidcad_auth` (accounts, companies, payments; **no content**), `bidcad_rules` (no login, owns the functions), `bidcad_backup`. What each may do: ADR-0009 §4.1.
- **Functions with `security definer`** are few and stand only in the files `*_rules.sql`. Always `set search_path = bidcad, pg_temp`, always `revoke all … from public` in the same transaction, tested in raw SQL as every kind of person. `select … for share` needs the right to update: that is one reason why it only happens inside them.
- **In policies** wrap calls as `(select bidcad.may('look', 'holder'))`, so that they run once per query and not once per row. A policy never trusts a role set by the server; `may` reads membership, seat and payment itself.
- **Lock order** in every transaction: action key, company, account, session, membership, seat, pen, drawing.
- **On the disk before it counts:** never switch off `fsync` or `synchronous_commit`.
- **Pools**: 15 content, 5 accounts, 3 for calls of AIs, 3 for jobs; `acquire_timeout` 5 s, then 503; `statement_timeout` 15 s. Never hold a transaction while waiting for an upload, a tab, a mail server or the payment provider.
- **Pagination**: keyset (`(created_at, id) < ($1,$2) order by … limit $3`), never `OFFSET` on large tables; `limit` ≤ 200.

```rust
let mut tx = TenantTx::begin(&state.app, &access).await?;            // sets workspace, account, session for this transaction
let drawing = open_drawing(&mut tx, id, Action::Look).await?;        // DrawingRef, or NotFound
let row = sqlx::query_as!(DrawingRow, r#"select id, name, head_seq from bidcad.drawings where tenant_id = $1 and id = $2"#,
    access.tenant(), drawing.id()).fetch_one(&mut *tx).await?;
```

## 7. Files and history

- Keys are `t/<tenant>/<random>`, never the hash and never a name or a person. Equal files are stored once **only inside one drawing**. The server hashes the bytes it stores itself and never answers "I have that already".
- Everything through `FileStore`; the database knows keys, never paths. A file counts only when it is forced to the disk; only then may `finish_upload` answer, a mark count or a row go.
- **Records** (ADR-0009 §3.1, §3.3): a head, which the server checks (this drawing, known format, next place in the row, same step or the next one, `before` equal to the last `after`), and a body, which it keeps as it came. A record holds a result; nobody ever runs it. Who did it comes from the session, whether an AI did it from the calls the server passed on. Records with the same step number are one step of the history.
- **Rows never become many** (ADR-0009 §3.6): records go into a block file at a mark, or when a drawing has 4 MiB of them, or an account 64 MiB. The block is read again and compared before its rows go. Steps are removed *for good* only at a mark.
- Files are served only through the API: sanitized RFC 6266 file name, `nosniff`, `Range`/`If-None-Match`, `Cache-Control: private`.
- Never trust the content type or length a client declares; check the first bytes and the caps. That is all the server ever looks at.
- **The browser packs versions** (zstd, as a difference to an older one). On upload the server checks without unpacking: size and SHA-256 of what arrived, the unpacked size in the head of the frame (as named, at most 256 MB), the window (at most 128 MB), reference and rank. Never add up the blocks: that sum is larger than the true size and refuses honest versions. Whoever unpacks stops hard at the named size. The values are in `crates/server-core/history.json` (ADR-0009 §3.6).
- **Remove nothing** (rows packed into a block, steps older than the last 1,000) before what takes its place is on the disk, was unpacked once and compared. What is removed for good is first marked, and its bytes go 30 days later, because there is no copy (R-95). One such job at a time, at most 300 MB.
- **No quota.** Never refuse a save, a new drawing or a file because somebody has much; high use and fast growth are told to us. Above 80 % of a share small senders go first, and in the last 10 % only the account that filled most of the rest waits.

## 8. Who is asking, and what they may do

- **Identity** = cookie `__Host-session` **and** pass (`X-Place-Pass`) of the same live session, from a network that made a proof. The extractor yields `Access { account, session, tenant }`. The workspace is named in the path (`/api/v1/w/{workspace}/…`) and looked up; it is never believed. The socket opens with a proof, not with a pass (ADR-0009 §2.1).
- **Rights** come from `permissions.json` alone. An operation is allowed when the file says so for this person, this drawing and this state of payment. Never write a role into an `if`. Extra proofs (`key`, `password`, `usual browser`) are declared there too. With each object the server returns `can: [...]`; the interface shows exactly that.
- **Ending** a session goes through `bidcad.end_session(session, reason)` and nothing else.
- **Nothing twice (R-88):** every changing operation takes an `Idempotency-Key` and runs inside `TenantTx::once(key, fingerprint, …)`, which stores key, effect and answer in one transaction. Outside effects (payment provider, mail) are written as a row first and carried out after the commit, with the id of that row as their key. An order at the provider is closed there (`void`) before it is replaced, and there is one renewal per workspace and period, made by us and never from a payment (ADR-0009 §7). Never add a guard of your own in a route.
- **Isolation table** (`apps/server/tests/isolation/`): each operation, socket message and MCP tool has a row, run as nobody, another person, another company, a colleague, an administrator, an invited person without a seat, the owner without and with a seat, a former member, one who stopped paying, a closed place, and the rightful person. `every_operation_has_a_case` fails for a missing row.
- **Two walls, tested one at a time**: the server with a role that ignores row security, and the database with raw SQL.
- Comparing secrets: `Mac::verify_slice` or `subtle::ConstantTimeEq`, never `==`. Store only hashes of tokens, tickets, cookies and links.
- Each change writes `audit_log` in the same transaction, without any content of a drawing. Administrators never see names of drawings in it.

## 9. OpenAPI → TypeScript client

- Annotate every handler with `#[utoipa::path(...)]` (operation id, tags, `security`, request body, all responses incl. `Problem`), every DTO with `#[derive(Serialize, Deserialize, ToSchema)]`. DTOs are separate from DB rows.
- `bidcad-server --print-openapi > packages/api-client/openapi.json` (also exposed at `/api/v1/openapi.json` in dev). Then `pnpm --filter api-client generate` runs `openapi-typescript` + `openapi-fetch` and writes `src/schema.d.ts` + hooks. Generated files are committed and **never hand-edited**.
- Contract test (gate): regenerate in a temp dir and fail on diff; also assert every route in the router has an OpenAPI entry (`utoipa-axum` `routes!` guarantees it when used consistently — never register a route with plain `.route()`; `/ws/place` and `/mcp` have their entry in the isolation table by name).
- Breaking changes require a new `/api/v2` or an additive change; renaming an operation id is a breaking change for the TS hooks.

## 10. Observability

- `tracing` spans per request (method, route template via `MatchedPath`, status, request id, workspace id). Never in a log: cookies, passes, tokens, links, mail addresses, names of drawings, content. The test `logs_hold_no_secret` reads the logs of the whole test run.
- JSON logs to stdout, filter from `BIDCAD_LOG` (`info,sqlx=warn,tower_http=info`). OpenTelemetry OTLP when `BIDCAD_OTLP_ENDPOINT` is set; failures of the exporter never affect requests.
- Measure from the first day what the design assumes: bytes per record, snapshot and person, disk used against the share, waiting time of each pool, sockets, AI calls per minute, age of the oldest unsent mail, differences found by the daily comparison with the payment provider.
- `/api/v1/health` = process alive (no deps); `/api/v1/ready` = DB `select 1` + storage `head` within 1 s, returns 503 during shutdown.

## 11. Graceful shutdown

```rust
let listener = tokio::net::TcpListener::bind(cfg.listen_addr).await?;
axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
    .with_graceful_shutdown(shutdown_signal(state.shutting_down.clone()))
    .await?;
state.jobs.drain(Duration::from_secs(30)).await;     // mail, jobs on files, questions to the payment provider
state.db.close().await;
telemetry::shutdown();                                 // flush OTLP

async fn shutdown_signal(flag: Arc<AtomicBool>) {
    let ctrl_c = tokio::signal::ctrl_c();
    let mut term = tokio::signal::unix::signal(SignalKind::terminate()).expect("signal handler"); // startup-only; map to error in real code
    tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
    flag.store(true, Ordering::SeqCst);   // /ready now returns 503
}
```
In real code return `Result` rather than `expect` (the lint forbids it). Shutdown order: stop accepting → readiness 503 → drain in-flight (30 s cap) → close frames to the sockets (tabs connect again with a random delay) → drain jobs → close pools → flush telemetry.

## 12. Overload

What waits and what is refused is decided in ADR-0009 §8.6; keep its order: jobs, AI calls, old versions, uploads, new logins, and **last of all records and payments**. Rules for the code: a semaphore in front of everything that costs memory or processor, acquired **before** the body is read; 503 with `Retry-After` after 5 s; no unbounded channel, map or list; password hashes in `spawn_blocking`, two at once, one of them for known browsers of accounts with a membership, and an account stands in each line only once. The cookie of a live session is checked before a socket is accepted.

## 13. Integration tests (Docker Postgres, always torn down)

- Unit tests of services use `#[sqlx::test(migrations = "./migrations")]` when a DB is available; everything else uses in-memory fakes (`FakeClock`, `MemoryFiles`, `FakeProvider`, `FakeMail`).
- Integration tests start a **labelled** Postgres via `scripts/test-db.sh up|down` (does not exist yet, P15.2 makes it; wraps `docker compose -f docker/compose.yaml --profile test`): every resource labelled `com.bidcad.project=bidcad`, random host port, `tmpfs` data dir, healthcheck. The harness reads `BIDCAD_TEST_DATABASE_URL`. **In the gate a missing test database is a failure**; outside it the tests are skipped with a loud message.
- `apps/server/tests` drives the router with `tower::ServiceExt::oneshot` (no sockets), creates a fresh database per test with the **real roles**, and drops it afterwards. Tests that connect as the owner of the tables prove nothing about row security.
- Races (two confirms, take-over against append, leaving against hand-over, two equal keys) run against the real database, repeated with random timing.
- **Teardown is mandatory**: `scripts/test-db.sh down`; on any abort run `scripts/cleanup.sh`. Never `docker system prune`, never touch unlabelled containers. Verify with `docker ps --filter label=com.bidcad.project=bidcad` before reporting.
- Minimum per feature: happy path; the rows of the isolation table; the tests that ADR-0009 §9.5 names for your piece, **each seen to fail without its defence**; validation 422 with field errors; the same key twice, at once, and with another content; oversized body → 4xx; hostile input via `proptest` (huge names, NULs, unicode confusables, path traversal in filenames); migration from empty and from the previous schema.
- Run scoped: `scripts/test-scope.sh rust bidcad-server-core` or `scripts/test-scope.sh rust bidcad-server <filter>`.

## 14. Pitfalls

- Adding a crate of the engine "only for a type", starting another program, or a conversion, thumbnail, render, export or plot on the server: forbidden (R-90), and `server_has_no_engine` fails.
- Checking a right at the start of a slow request and writing at its end; writing content in any other way than through the functions of the database.
- A role in an `if`, a permission that is not in the file, a route without a row in the isolation table, a changing operation without `once`.
- Treating a message of the payment provider as truth instead of asking for the state; sending a request to the provider before the order is stored.
- Answering "saved" or deleting a row while the file is only in memory; a queue or a ceiling without a share per account; code or columns that wait for a copy outside.
- Holding a DB transaction or connection while awaiting an upload, a tab or an external HTTP call → pool starvation.
- Collecting request bodies into memory; unbounded `Json<Vec<_>>`; missing body limits.
- `String` errors, `anyhow` in library crates (use `thiserror`; `anyhow` only in `main`); returning `sqlx::Error` text to clients.
- `SELECT *` (use explicit columns so `query!` stays stable); `OFFSET` pagination; missing indexes on new FKs.
- Forgetting `.sqlx` regeneration; editing an applied migration.
- Believing `X-Forwarded-For` from anybody but `BIDCAD_TRUSTED_PROXY`.
- Using `tokio::spawn` for CPU work or `std::thread::sleep` in async code.
- Dependency added without `cargo deny check`/`cargo machete` passing (ask `dependency-manager`).

## 15. Done means
- `scripts/test-scope.sh rust bidcad-server-core` and `... bidcad-server` green (plus DB-backed tests with the labelled Postgres up, then torn down).
- `cargo fmt`, `cargo clippy -p <crate> --all-targets -- -D warnings` clean locally (scoped); `.sqlx` regenerated and committed; OpenAPI + `packages/api-client` regenerated and committed when contracts changed.
- Isolation, permission, race, hostile-input and error-shape tests included; no secrets or dev data in repo.
- Docker resources with label `com.bidcad.project=bidcad` removed, private `CARGO_TARGET_DIR` deleted, no server process left running; handoff report lists files, commands, results.
- You did **not** run `scripts/gate.sh` (orchestrator only — see `quality-gate`).
