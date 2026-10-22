---
name: axum-backend
description: Use when writing or reviewing the Rust server — apps/server (binary) or crates/server-core (domain services): routes, sqlx queries and migrations, auth/sessions, authorization, blob storage, OpenAPI, error handling, observability, running the CAD engine for conversion/plot, or server integration tests.
---

# BidCad Axum backend

Authoritative source: `plan.md` §3.2, §5.7, §6 Phase 7, §10. `REGLAS.md` overrides. All text English.

## 0. Pinned stack

| Concern | Crate / version |
|---|---|
| HTTP | `axum 0.8.9`, `tokio 1.54`, `tower-http 0.7` (trace, cors, compression, limit, timeout, request-id, set-header) |
| DB | PostgreSQL **18**, `sqlx 0.9` (`postgres`, `runtime-tokio`, `tls-rustls`, `uuid`, `time`, `migrate`) — compile-time checked `query!`/`query_as!` |
| Blobs | `object_store 0.14` (LocalFileSystem in dev, S3-compatible in prod) |
| API contract | `utoipa 6` + `utoipa-axum` → OpenAPI 3.1 → `packages/api-client` |
| Errors | `thiserror 2` ; wire format RFC 9457 `application/problem+json` |
| Auth | `argon2` 0.6 (argon2id), opaque tokens, optional `openidconnect` 4 |
| IDs / time | `uuid` v7, `time` 0.3 |
| Observability | `tracing`, `tracing-subscriber` (JSON), OpenTelemetry OTLP |
| MCP | `rmcp` 3.6 (separate task; mounted at `/mcp`) |
| Tests | `cargo-nextest`, `insta`, `proptest` |

Layering (xtask `layers` enforces): `crates/server-core` is **L6** and is the only place with domain logic; `apps/server` only wires config, router, middleware and process lifecycle. Nothing below L5 may depend on `axum`, `tokio` or `sqlx`. Never add `unsafe`; production code has no `unwrap/expect/panic!/unreachable!/todo!/unimplemented!` (crate-level `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]`; tests may `#![allow]` them).

## 1. Layout

```
apps/server/
  Cargo.toml  build.rs?(none)  .sqlx/            # offline query data, committed
  migrations/0001_init.sql …                      # sqlx migrations, forward-only
  src/main.rs                                     # parse env → run()
  src/app.rs                                      # build_router(AppState) -> Router
  src/config.rs                                   # Config::from_env()
  src/middleware/{auth,csrf,rate_limit,request_id,security_headers}.rs
  src/routes/{auth,me,orgs,projects,drawings,shares,convert,plot,health}.rs
  src/openapi.rs                                  # ApiDoc, `--print-openapi` flag
crates/server-core/
  src/lib.rs
  src/{auth,orgs,projects,drawings,versions,shares,storage,audit,engine_pool}/mod.rs
  src/error.rs  src/ids.rs  src/clock.rs          # Clock trait for tests
```
Routes are thin: extract → call a `server-core` service → map to DTO. Services take `&PgPool`/`&Tx`, a `Principal`, and plain values; they return `Result<T, CoreError>`. No `axum` types in `server-core`.

## 2. Config (environment only)

- Every setting comes from env vars prefixed `BIDCAD_` (`BIDCAD_DATABASE_URL`, `BIDCAD_LISTEN_ADDR`, `BIDCAD_STORAGE_URL`, `BIDCAD_PUBLIC_URL`, `BIDCAD_COOKIE_DOMAIN`, `BIDCAD_MAX_UPLOAD_BYTES` default 512 MiB, `BIDCAD_OTLP_ENDPOINT`, `BIDCAD_ENGINE_TIMEOUT_SECS`, `BIDCAD_ENGINE_MEMORY_MB`, `BIDCAD_SESSION_TTL_HOURS`, `BIDCAD_LOG`).
- No config files, no secrets in the repo; `.env.example` documents names with dummy values only. `Config::from_env()` returns `Result<Config, ConfigError>` listing **all** missing/invalid vars at once; secrets implement `Debug` as `"<redacted>"` (newtype `Secret<String>`).
- Parse once in `main`, pass `Arc<Config>` inside `AppState`; never read `std::env` elsewhere (clippy `disallowed-methods` in `clippy.toml`).

## 3. Application state and router

```rust
#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub store: Arc<dyn object_store::ObjectStore>,
    pub cfg: Arc<Config>,
    pub engine: Arc<EnginePool>,
    pub clock: Arc<dyn Clock>,
}

pub fn build_router(state: AppState) -> Router {
    let (router, api) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api/v1/auth", routes::auth::router())
        .nest("/api/v1/orgs", routes::orgs::router())
        .nest("/api/v1/projects", routes::projects::router())
        .nest("/api/v1/drawings", routes::drawings::router())
        .nest("/api/v1/shares", routes::shares::router())
        .routes(utoipa_axum::routes!(routes::health::health, routes::health::ready))
        .split_for_parts();
    router
        .route("/api/v1/openapi.json", get(move || async move { Json(api) }))
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
                .layer(TraceLayer::new_for_http().make_span_with(make_span))
                .layer(PropagateRequestIdLayer::x_request_id())
                .layer(TimeoutLayer::new(Duration::from_secs(30)))
                .layer(RequestBodyLimitLayer::new(1024 * 1024))   // default 1 MiB; upload routes override
                .layer(CompressionLayer::new())
                .layer(from_fn(security_headers)),
        )
        .with_state(state)
}
```
Notes for axum 0.8: path params use `/{id}` (not `/:id`); `Option<T>` extractors need `OptionalFromRequestParts`; handlers are `async fn` with extractors in order, body extractor last; use `#[derive(FromRequestParts)]`-style custom extractors (`AuthUser`, `OrgRole<R>`) rather than manual header parsing.

Upload routes (`POST /api/v1/drawings`, `/convert`) use `DefaultBodyLimit::max(cfg.max_upload_bytes)` plus `RequestBodyLimitLayer` of the same value, and **stream** the body to a temp object (`object_store::MultipartUpload`), hashing SHA-256 on the fly — never `Bytes`-collect 512 MiB in memory.

## 4. Error model: RFC 9457 problem+json

One error enum per layer with `thiserror`; one conversion to the wire format in `apps/server`.

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("resource not found")] NotFound,
    #[error("authentication required")] Unauthenticated,
    #[error("permission denied")] Forbidden,
    #[error("validation failed")] Validation(Vec<FieldError>),
    #[error("conflict: {0}")] Conflict(&'static str),
    #[error("payload too large")] TooLarge,
    #[error("rate limited")] RateLimited { retry_after_secs: u64 },
    #[error("engine failure: {0}")] Engine(&'static str),
    #[error("storage failure")] Storage(#[from] object_store::Error),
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
- Authz failures on resources the caller cannot see return `404`, not `403`, to avoid existence leaks.
- `Retry-After` header on 429; `WWW-Authenticate` on 401 for bearer tokens.
- Every problem `type` URI is documented in `docs/api.md`; the OpenAPI declares `Problem` as the default error response of every operation.
- A panic layer (`CatchPanicLayer`) turns handler panics into the generic 500 problem (native build is `panic=unwind`), logs the panic payload + request id, and increments a metric. The process stays alive.

## 5. Database (sqlx 0.9, PostgreSQL 18)

- **Compile-time checked queries**: use `sqlx::query!`/`query_as!`/`query_scalar!` with literal SQL. No string-built SQL; dynamic filters use `QueryBuilder` with `push_bind` only.
- **Offline mode**: `SQLX_OFFLINE=true` in the gate and CI; `.sqlx/` is committed. After changing any query or migration run (against the dev Postgres, scoped): `cargo sqlx prepare --workspace -- --all-targets` and commit the diff. A stale `.sqlx` fails compilation in offline mode — that is the signal.
- **Migrations** live in `apps/server/migrations/NNNN_name.sql` (timestamp or sequence, never edited after merge; fix forward with a new migration). `sqlx::migrate!("./migrations")` runs at startup only when `BIDCAD_AUTO_MIGRATE=true` (dev); production runs `bidcad-server migrate` as a separate step. Migrations must be re-runnable against an empty DB in tests and backward compatible with the previous app version (expand → migrate → contract).
- Schema conventions: `id uuid primary key default uuidv7()` (PG18 native), `created_at/updated_at timestamptz not null default now()`, soft delete via `deleted_at`, FKs with explicit `on delete`, `check` constraints for enums (or PG enums), indexes for every FK and every list/filter path, `citext` for emails, unique `(org_id, name)` where applicable. Tables: `users`, `sessions`, `organizations`, `memberships(role)`, `projects`, `drawings`, `drawing_versions` (immutable; `blob_sha256`, `size`, `format`, `engine_version`), `shares`, `comments`, `api_tokens`, `audit_log`.
- **Least-privilege roles**: migrations run as `bidcad_migrator`; the app connects as `bidcad_app` with DML only on its tables (no DDL, no superuser). `audit_log` is insert-only for `bidcad_app` (`revoke update, delete`).
- Pool: `PgPoolOptions::new().max_connections(cfg.db_max).acquire_timeout(5s).test_before_acquire(true)`; `statement_timeout` set per connection (`after_connect`) to 15 s. Transactions: `let mut tx = pool.begin().await?; … tx.commit().await?;` — never hold a tx across an engine call or blob upload.
- Pagination: keyset (`(created_at, id) < ($1,$2) order by … limit $3`), never `OFFSET` on large tables; cap `limit` ≤ 200.

```rust
let row = sqlx::query_as!(
    DrawingRow,
    r#"select d.id, d.name, d.project_id, d.current_version_id
       from drawings d
       join projects p on p.id = d.project_id
       join memberships m on m.org_id = p.org_id and m.user_id = $2
       where d.id = $1 and d.deleted_at is null"#,
    drawing_id, principal.user_id
).fetch_optional(&mut *tx).await?.ok_or(CoreError::NotFound)?;
```

## 6. Blob storage (content-addressed)

- Key = `blobs/<first-2-hex>/<sha256-hex>`; the version row stores `blob_sha256`. Same bytes ⇒ same object ⇒ cheap versions.
- Upload flow: stream into `tmp/<uuid>` while hashing → on completion compute sha256 → `store.head(final)`; if present delete tmp, else `copy`/`rename` to final → insert version row in a tx. A crashed upload leaves only `tmp/*`; a janitor task deletes `tmp/` older than 24 h.
- Never trust client-declared content type/length; sniff magic (`AC10…` DWG, `0\nSECTION` / `AutoCAD Binary DXF` DXF) and enforce caps: 512 MB in, per-org quotas.
- Blobs are immutable. Deleting a version removes the row; a GC job removes blobs with zero references (mark & sweep, with a 7-day grace period).
- Downloads set `Content-Disposition` with a sanitized RFC 6266 filename, `X-Content-Type-Options: nosniff`, and honour `Range`/`If-None-Match` (ETag = sha256).

## 7. Authentication

- Passwords: **argon2id** (`Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(19*1024, 2, 1, None)?)` as minimum; tune to ≈ 50–100 ms on the prod box), PHC string stored, per-hash random salt (`SaltString::generate(&mut OsRng)`), constant-time verify, rehash on login if params changed. Run hashing/verification in `spawn_blocking`. Min length 12, max 256, no composition rules, check against a small breached-password list.
- **Opaque session tokens**: 32 random bytes from `OsRng` → base64url; the DB stores only `sha256(token)`. Cookie `bidcad_session=<token>; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=…`; sliding expiry with absolute max; rotate on login and privilege change; delete on logout/password change (revoke all sessions).
- **CSRF double-submit**: on login also set `bidcad_csrf=<random>` (not HttpOnly, `Secure`, `SameSite=Lax`); every unsafe method (`POST/PUT/PATCH/DELETE`) on cookie-authenticated routes must send the same value in `X-CSRF-Token`; compare with `subtle::ConstantTimeEq`. Bearer-token (API token) requests skip CSRF but cannot use cookies. Reject cross-origin unsafe requests whose `Origin` ≠ `BIDCAD_PUBLIC_URL`.
- **API tokens**: `bc_<random 32 bytes b64url>`; shown once; store `sha256` + prefix (first 8 chars) + scopes + expiry + last_used; used by MCP and automation via `Authorization: Bearer`.
- **Rate limiting** (tower-governor style, keyed by IP + route class and by account for login): login/sign-up/reset 5 per minute per IP+identifier with exponential backoff, 429 + `Retry-After`; general API 300/min per session; uploads concurrency cap per user. Login errors are uniform ("invalid credentials") and take constant time (verify against a dummy hash when the user does not exist).
- Email verification / password reset: single-use random tokens stored hashed with 1 h expiry; delivery goes through an `EmailSender` trait (logs in dev) because the provider is an owner decision.
- OIDC SSO (optional): `openidconnect` code flow with PKCE, state + nonce stored server-side, provider config from env.
- Security headers on every response: `Strict-Transport-Security`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Permissions-Policy`, CSP (no inline scripts; `frame-ancestors 'none'`), and **COOP `same-origin` + COEP `require-corp`** for cross-origin isolation (needed by SharedArrayBuffer/wasm threads). Caddy sets the same in production; the Axum value is the fallback for the test server.

## 8. Authorization (per resource)

- Roles per organization: `owner > admin > editor > viewer`. A share link grants a role scoped to one project/drawing (`view`/`comment`/`edit`) with expiry and revocation.
- Implement as an explicit policy function in `server-core`, **not** scattered `if`s:
  ```rust
  pub enum Action { Read, Comment, Write, ManageMembers, ManageOrg, Delete }
  pub async fn authorize(tx: &mut PgConnection, p: &Principal, res: ResourceRef, a: Action) -> Result<Role, CoreError>
  ```
  Every service method calls it first and the SQL also scopes by membership (defence in depth). Missing grant → `NotFound` for reads on foreign resources, `Forbidden` where the caller can see the resource but lacks the role.
- An **authorization matrix test** enumerates (role × action × resource kind × ownership) and asserts the expected status; adding an endpoint without a matrix row fails a meta-test that walks the OpenAPI operations.
- The last owner of an org cannot be removed or demoted (DB trigger/constraint + service check).
- Every state-changing call writes an `audit_log` row (actor, org, action, target, request id, ip hash) in the same transaction.

## 9. OpenAPI → TypeScript client

- Annotate every handler with `#[utoipa::path(...)]` (operation id, tags, `security`, request body, all responses incl. `Problem`), every DTO with `#[derive(Serialize, Deserialize, ToSchema)]`. DTOs are separate from DB rows.
- `bidcad-server --print-openapi > packages/api-client/openapi.json` (also exposed at `/api/v1/openapi.json` in dev). Then `pnpm --filter api-client generate` runs `openapi-typescript` + `openapi-fetch` and writes `src/schema.d.ts` + hooks. Generated files are committed and **never hand-edited**.
- Contract test (gate): regenerate in a temp dir and fail on diff; also assert every route in the router has an OpenAPI entry (`utoipa-axum` `routes!` guarantees it when used consistently — never register a route with plain `.route()` except `/ws` and `/mcp`).
- Breaking changes require a new `/api/v2` or an additive change; renaming an operation id is a breaking change for the TS hooks.

## 10. Observability

- `tracing` spans per request (method, route template via `MatchedPath`, status, request id, user id when known); no PII, tokens, cookies or drawing contents in logs. JSON logs to stdout (`tracing_subscriber::fmt().json()`), filter from `BIDCAD_LOG` (`info,sqlx=warn,tower_http=info`).
- OpenTelemetry OTLP exporter when `BIDCAD_OTLP_ENDPOINT` is set (traces + metrics: request latency histogram, engine task duration, queue depth, DB pool usage). Exporter failures never affect requests.
- `/api/v1/health` = process alive (no deps); `/api/v1/ready` = DB `select 1` + storage `head` within 1 s, returns 503 during shutdown.

## 11. Graceful shutdown

```rust
let listener = tokio::net::TcpListener::bind(cfg.listen_addr).await?;
axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
    .with_graceful_shutdown(shutdown_signal(state.shutting_down.clone()))
    .await?;
state.engine.drain(Duration::from_secs(30)).await;   // wait for running engine tasks
state.db.close().await;
telemetry::shutdown();                                 // flush OTLP

async fn shutdown_signal(flag: Arc<AtomicBool>) {
    let ctrl_c = tokio::signal::ctrl_c();
    let mut term = tokio::signal::unix::signal(SignalKind::terminate()).expect("signal handler"); // startup-only; map to error in real code
    tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
    flag.store(true, Ordering::SeqCst);   // /ready now returns 503
}
```
In real code return `Result` rather than `expect` (the lint forbids it). Shutdown order: stop accepting → readiness 503 → drain in-flight (30 s cap) → drain engine/WebSocket hubs (send close frames) → close pool → flush telemetry.

## 12. Running the CAD engine on the server

The engine (`bidcad-engine`, `bidcad-io`, `bidcad-dwg`, `bidcad-render`) is CPU-heavy and synchronous. Rules:
- **Never** call it on an async worker thread. Use an `EnginePool`: a semaphore (permits = `min(cores-1, cfg)`), then `tokio::task::spawn_blocking` for every conversion/plot/render/thumbnail job.
- **Timeout**: `tokio::time::timeout(cfg.engine_timeout, handle)`; on timeout the awaiting request returns `504`/`422` immediately and the job is marked cancelled through an `Arc<AtomicBool>` checked by the engine's cooperative cancel points. For hard isolation of untrusted DWG/DXF (default for `/convert` and `/plot`) run the job in a **child process** (`bidcad-cli convert …` with `RLIMIT_AS`/`RLIMIT_CPU` via `setrlimit` in `pre_exec`, cgroup memory cap in containers, stdin/stdout bytes, killed on timeout). The in-process path is only for trusted, already-validated blobs.
- **Memory caps**: input ≤ 512 MB, output ≤ configured cap, child `RLIMIT_AS = cfg.engine_memory_mb`, entity count limits are enforced inside the engine's hostile-input rules. A job exceeding limits yields a problem `type: .../engine-limit`.
- **Panic containment**: `spawn_blocking` returns `JoinError` on panic → map to `CoreError::Engine("engine failed")`, log with the input sha256, never crash the server. Keep `panic = "unwind"` on the server profile (not `abort`).
- Collaboration hubs (Phase 8) own one headless `Session` per drawing inside a dedicated blocking thread with a bounded command channel; each applied op has a time budget.
- Never write to arbitrary paths: the engine's virtual filesystem gets only the project's blobs; xref/LISP file access is mapped to that VFS.
- Engine results are deterministic; add a golden (`insta`) test per conversion route using synthetic drawings only.

## 13. Integration tests (Docker Postgres, always torn down)

- Unit tests of services use `#[sqlx::test(migrations = "../../apps/server/migrations")]` when a DB is available; everything else uses in-memory fakes (`FakeClock`, `MemoryStore = object_store::memory::InMemory`).
- Integration tests start a **labelled** Postgres via the repo helper `scripts/test-db.sh up|down` (wraps `docker compose -f docker/compose.yaml --profile test`): image `postgres:18-alpine`, every resource labelled `com.bidcad.project=bidcad`, random host port, `tmpfs` data dir, healthcheck. Test harness reads `BIDCAD_TEST_DATABASE_URL`; if unset the DB tests are skipped with a loud message (not silent pass).
- A test binary `tests/api.rs` builds the router with `build_router`, drives it with `tower::ServiceExt::oneshot` (no sockets), creates a fresh database per test (`create database test_<uuid>` + migrate) and drops it afterwards.
- **Teardown is mandatory**: `scripts/test-db.sh down` runs `docker compose down -v --remove-orphans` for the labelled project; on any abort run `scripts/cleanup.sh`. Never `docker system prune`, never touch unlabelled containers. Verify with `docker ps --filter label=com.bidcad.project=bidcad` before reporting.
- Test list (minimum per feature): happy path; unauthenticated 401; wrong role 403/404; validation 422 with field errors; rate limit 429; CSRF missing/invalid; idempotency of retry; hostile input via `proptest` (huge names, NULs, unicode confusables, path traversal in filenames); migration up from empty and from previous schema.
- Run scoped: `scripts/test-scope.sh rust bidcad-server-core` or `scripts/test-scope.sh rust bidcad-server <filter>`.

## 14. Pitfalls

- Holding a DB transaction or connection while awaiting an engine job, upload or external HTTP call → pool starvation.
- Collecting request bodies into memory; unbounded `Json<Vec<_>>`; missing body limits.
- `String` errors, `anyhow` in library crates (use `thiserror`; `anyhow` only in `main`).
- Logging tokens/cookies/passwords; returning `sqlx::Error` text to clients.
- Comparing secrets with `==`; using `rand::thread_rng` for tokens (use `OsRng`).
- `SELECT *` (use explicit columns so `query!` stays stable); `OFFSET` pagination; missing indexes on new FKs.
- Forgetting `.sqlx` regeneration; editing an applied migration.
- Cookie flags missing in dev because of HTTP: use `Secure` always and test over `localhost` (browsers treat it as secure context).
- Adding a route without `utoipa::path`, authorization call, audit entry, and matrix test row.
- Using `tokio::spawn` for CPU work or `std::thread::sleep` in async code.
- Dependency added without `cargo deny check`/`cargo machete` passing (ask `dependency-manager`).

## 15. Done means
- `scripts/test-scope.sh rust bidcad-server-core` and `... bidcad-server` green (plus DB-backed tests with the labelled Postgres up, then torn down).
- `cargo fmt`, `cargo clippy -p <crate> --all-targets -- -D warnings` clean locally (scoped); `.sqlx` regenerated and committed; OpenAPI + `packages/api-client` regenerated and committed when contracts changed.
- Authorization matrix, hostile-input and error-shape tests included; no secrets or dev data in repo.
- Docker resources with label `com.bidcad.project=bidcad` removed, private `CARGO_TARGET_DIR` deleted, no server process left running; handoff report lists files, commands, results.
- You did **not** run `scripts/gate.sh` (orchestrator only — see `quality-gate`).
