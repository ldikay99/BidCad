---
name: axum-backend
description: Use when writing or reviewing the Rust server — apps/server (binary) or crates/server-core (domain services): routes, sqlx queries and migrations, host context (HostContextProvider, signed proxy headers), permissions, blob storage, OpenAPI, error handling, observability, running the CAD engine for conversion/plot, or server integration tests.
---

# BidCad Axum backend

> **Changed 2026-12-24:** R-33 is superseded by R-62 to R-70. BidCad has its own accounts, sessions, companies and memberships. Where this skill says there are none, `docs/adr/0009-*` and phase 15 of `plan.md` win.

Authoritative source: `plan.md` §3.2, §5.7, §5.9, §6 Phase 7, §10. `REGLAS.md` overrides (R-33: no login, no accounts, no user/organization management; R-34 and D-14: identity, tenancy and permissions come from the host product). All text English.

## 0. Pinned stack

| Concern | Crate / version |
|---|---|
| HTTP | `axum 0.8.9`, `tokio 1.54`, `tower-http 0.7` (trace, cors, compression, limit, timeout, request-id, set-header) |
| DB | PostgreSQL **18**, `sqlx 0.9` (`postgres`, `runtime-tokio`, `tls-rustls`, `uuid`, `time`, `migrate`) — compile-time checked `query!`/`query_as!` |
| Blobs | `object_store 0.14` (LocalFileSystem in dev, S3-compatible in prod) |
| API contract | `utoipa 6` + `utoipa-axum` → OpenAPI 3.1 → `packages/api-client` |
| Errors | `thiserror 2` ; wire format RFC 9457 `application/problem+json` |
| Host-context signature | `hmac` 0.13, `sha2` 0.11, `subtle` 2.6, `hex` 0.4 (HMAC-SHA256 verify, constant-time compare) |
| IDs / time | `uuid` v7, `time` 0.3 |
| Observability | `tracing`, `tracing-subscriber` (JSON), OpenTelemetry OTLP |
| MCP | `rmcp` 3.6 (separate task; mounted at `/mcp`) |
| Tests | `cargo-nextest`, `insta`, `proptest` |

Layering (xtask `layers` enforces): `crates/server-core` is **L6**, is the only place with domain logic and is a **library first**: it exposes `pub fn router(state: AppState, host: Arc<dyn HostContextProvider>) -> axum::Router` so a future Rust backend of the host can mount it. `apps/server` is a thin binary that only wires config, the chosen provider, `router(...)` and process lifecycle. Nothing below L5 may depend on `axum`, `tokio` or `sqlx`. Never add `unsafe`; production code has no `unwrap/expect/panic!/unreachable!/todo!/unimplemented!` (crate-level `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::todo, clippy::unimplemented)]`; tests may `#![allow]` them).

## 1. Layout

```
apps/server/
  Cargo.toml  .sqlx/                              # offline query data, committed
  src/main.rs                                     # parse env -> pick provider -> router() -> serve
  src/config.rs                                   # Config::from_env()
  src/openapi.rs                                  # `--print-openapi` flag
crates/server-core/
  migrations/0001_init.sql ...                    # sqlx migrations (schema `bidcad`), forward-only
  src/lib.rs                                      # pub fn router(state, host) -> Router
  src/host/{mod,context,local,trusted_proxy,extractor}.rs   # HostContext, HostContextProvider, providers, HostCtx
  src/middleware/{rate_limit,request_id,security_headers}.rs
  src/routes/{drawings,versions,convert,plot,jobs,health}.rs
  src/{workspaces,drawings,versions,jobs,storage,audit,engine_pool}/mod.rs
  src/error.rs  src/ids.rs  src/clock.rs          # Clock trait for tests
```
Routes are thin: extract `HostCtx` -> call a `server-core` service -> map to DTO. Services take `&PgPool`/`&Tx`, a `&HostContext`, and plain values; they return `Result<T, CoreError>`. No `axum` types outside `routes/`, `middleware/` and `host/extractor.rs`. There are **no** account, session, organization, membership, share-link or API-token modules: BidCad never stores identities.

## 2. Config (environment only)

- Every setting comes from env vars prefixed `BIDCAD_` (`BIDCAD_DATABASE_URL`, `BIDCAD_LISTEN_ADDR`, `BIDCAD_STORAGE_URL`, `BIDCAD_HOST_MODE` = `local` (default, loopback only) or `trusted-proxy`, `BIDCAD_HOST_SECRET` (required in `trusted-proxy` mode, redacted), `BIDCAD_MAX_UPLOAD_BYTES` default 512 MiB, `BIDCAD_OTLP_ENDPOINT`, `BIDCAD_ENGINE_TIMEOUT_SECS`, `BIDCAD_ENGINE_MEMORY_MB`, `BIDCAD_LOG`). BidCad sets no cookies, so there is no cookie/session config.
- `local` mode refuses to bind to a non-loopback address; `trusted-proxy` mode refuses to start without `BIDCAD_HOST_SECRET` of at least 32 bytes.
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

/// Public entry point of `bidcad-server-core`; the host (or `apps/server`) supplies the provider.
pub fn router(state: AppState, host: Arc<dyn HostContextProvider>) -> Router {
    let (router, api) = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api/v1/drawings", routes::drawings::router())
        .nest("/api/v1/jobs", routes::jobs::router())
        .routes(utoipa_axum::routes!(routes::convert::convert, routes::plot::plot))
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
                .layer(from_fn(security_headers))
                .layer(from_fn_with_state(state.clone(), rate_limit)),   // keyed by tenant + client IP
        )
        .layer(Extension(host))          // read by the HostCtx extractor
        .with_state(state)
}
```
Notes for axum 0.8: path params use `/{id}` (not `/:id`); `Option<T>` extractors need `OptionalFromRequestParts`; handlers are `async fn` with extractors in order, body extractor last; use custom extractors (`HostCtx`) rather than manual header parsing in handlers. `/health` and `/ready` do not take `HostCtx`.

Upload routes (`POST /api/v1/drawings`, `/convert`) use `DefaultBodyLimit::max(cfg.max_upload_bytes)` plus `RequestBodyLimitLayer` of the same value, and **stream** the body to a temp object (`object_store::MultipartUpload`), hashing SHA-256 on the fly — never `Bytes`-collect 512 MiB in memory.

## 4. Error model: RFC 9457 problem+json

One error enum per layer with `thiserror`; one conversion to the wire format in `apps/server`.

```rust
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("resource not found")] NotFound,
    #[error("host context missing or invalid")] Unauthenticated,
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
- A resource that exists in another tenant/project is indistinguishable from a missing one: `404`, never `403`. `403` only when the resource is in the caller's own workspace but `permissions` lacks the needed permission.
- Missing/invalid/expired/replayed host context -> `401` with a generic problem (never say which check failed to the client; log the reason with the request id). `Retry-After` header on 429.
- Every problem `type` URI is documented in `docs/api.md`; the OpenAPI declares `Problem` as the default error response of every operation.
- A panic layer (`CatchPanicLayer`) turns handler panics into the generic 500 problem (native build is `panic=unwind`), logs the panic payload + request id, and increments a metric. The process stays alive.

## 5. Database (sqlx 0.9, PostgreSQL 18)

- **Compile-time checked queries**: use `sqlx::query!`/`query_as!`/`query_scalar!` with literal SQL. No string-built SQL; dynamic filters use `QueryBuilder` with `push_bind` only.
- **Offline mode**: `SQLX_OFFLINE=true` in the gate and CI; `.sqlx/` is committed. After changing any query or migration run (against the dev Postgres, scoped): `cargo sqlx prepare --workspace -- --all-targets` and commit the diff. A stale `.sqlx` fails compilation in offline mode — that is the signal.
- **Migrations** live in `crates/server-core/migrations/NNNN_name.sql` (the library owns its schema; the host can run them via an exported `bidcad_server_core::migrate(&pool)`) (timestamp or sequence, never edited after merge; fix forward with a new migration). `sqlx::migrate!("./migrations")` runs at startup only when `BIDCAD_AUTO_MIGRATE=true` (dev); production runs `bidcad-server migrate` as a separate step. Migrations must be re-runnable against an empty DB in tests and backward compatible with the previous app version (expand → migrate → contract).
- Schema conventions: `id uuid primary key default uuidv7()` (PG18 native), `created_at/updated_at timestamptz not null default now()`, soft delete via `deleted_at`, FKs with explicit `on delete`, `check` constraints for enums (or PG enums), indexes for every FK and every list/filter path, unique `(workspace_id, name)` where applicable. All tables live in their own PostgreSQL **schema `bidcad`** (`create schema bidcad`; every migration qualifies names, the pool sets `search_path = bidcad`) so they coexist with the host's tables. Tables: `workspaces` (unique `(tenant_id, project_id)`; both are opaque host-supplied text/uuid, never foreign keys to host tables), `drawings`, `drawing_versions` (immutable; `blob_sha256`, `size`, `format`, `engine_version`, `author_user_id` = host `user_id` stored as an opaque string), `jobs` (conversions/plots), `audit_log`. There are no `users`, `sessions`, `organizations`, `memberships`, `roles`, `shares` or `api_tokens` tables (R-33).
- **Least-privilege roles**: migrations run as `bidcad_migrator`; the app connects as `bidcad_app` with DML only on the `bidcad` schema tables (no DDL, no superuser). `audit_log` is insert-only for `bidcad_app` (`revoke update, delete`).
- Pool: `PgPoolOptions::new().max_connections(cfg.db_max).acquire_timeout(5s).test_before_acquire(true)`; `statement_timeout` set per connection (`after_connect`) to 15 s. Transactions: `let mut tx = pool.begin().await?; … tx.commit().await?;` — never hold a tx across an engine call or blob upload.
- Pagination: keyset (`(created_at, id) < ($1,$2) order by … limit $3`), never `OFFSET` on large tables; cap `limit` ≤ 200.

```rust
let row = sqlx::query_as!(
    DrawingRow,
    r#"select d.id, d.name, d.workspace_id, d.current_version_id
       from bidcad.drawings d
       join bidcad.workspaces w on w.id = d.workspace_id
       where d.id = $1 and w.tenant_id = $2 and w.project_id = $3
         and d.deleted_at is null"#,
    drawing_id, ctx.tenant_id, ctx.project_id
).fetch_optional(&mut *tx).await?.ok_or(CoreError::NotFound)?;
```

## 6. Blob storage (content-addressed)

- Key = `blobs/<first-2-hex>/<sha256-hex>`; the version row stores `blob_sha256`. Same bytes ⇒ same object ⇒ cheap versions.
- Upload flow: stream into `tmp/<uuid>` while hashing → on completion compute sha256 → `store.head(final)`; if present delete tmp, else `copy`/`rename` to final → insert version row in a tx. A crashed upload leaves only `tmp/*`; a janitor task deletes `tmp/` older than 24 h.
- Never trust client-declared content type/length; sniff magic (`AC10…` DWG, `0\nSECTION` / the binary DXF sentinel) and enforce caps: 512 MB in, per-workspace quotas.
- Blobs are immutable. Deleting a version removes the row; a GC job removes blobs with zero references (mark & sweep, with a 7-day grace period).
- Downloads set `Content-Disposition` with a sanitized RFC 6266 filename, `X-Content-Type-Options: nosniff`, and honour `Range`/`If-None-Match` (ETag = sha256).

## 7. Host context (identity and tenancy come from the host)

BidCad has no login, no accounts, no password hashing, no session cookies, no CSRF tokens, no sharing links and no per-user API tokens. Every request is resolved to a `HostContext` by a pluggable provider. The browser never chooses its tenant: in `trusted-proxy` mode the context is only accepted when signed by the host's same-origin proxy.

```rust
// crates/server-core/src/host/context.rs
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostContext {
    pub tenant_id: String,
    pub project_id: String,
    pub user_id: String,
    pub display_name: String,
    pub permissions: BTreeSet<Permission>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission { Read, Write, Delete, Convert, Plot }

impl HostContext {
    pub fn require(&self, p: Permission) -> Result<(), CoreError> {
        if self.permissions.contains(&p) { Ok(()) } else { Err(CoreError::Forbidden) }
    }
}

// crates/server-core/src/host/mod.rs
#[async_trait::async_trait]
pub trait HostContextProvider: Send + Sync + 'static {
    /// Resolve the caller from the request head. `Unauthenticated` -> 401.
    async fn resolve(&self, head: &http::request::Parts) -> Result<HostContext, CoreError>;
}

// local.rs: standalone localhost, one fixed workspace, full permissions, no headers read.
pub struct LocalProvider { ctx: HostContext }
#[async_trait::async_trait]
impl HostContextProvider for LocalProvider {
    async fn resolve(&self, _: &http::request::Parts) -> Result<HostContext, CoreError> { Ok(self.ctx.clone()) }
}
```

**TrustedProxyProvider** (headers set by the host's same-origin proxy; the browser cannot forge the signature without `BIDCAD_HOST_SECRET`):

- `X-BidCad-Context`: JSON of `HostContext` (cap 8 KiB).
- `X-BidCad-Timestamp`: Unix seconds.
- `X-BidCad-Signature`: lower-case hex of `HMAC-SHA256(secret, timestamp + "." + context)` where `context` is the exact header bytes.
- Reject if `|now - timestamp| > 60 s` (injected `Clock`), if the signature does not verify (constant-time), if the JSON does not parse or has an empty `tenant_id`/`project_id`/`user_id`, or if the same signature was already seen inside the replay window (bounded in-memory LRU/TTL map of signatures kept for 2 x skew; multi-instance deployments may back it with `bidcad.replay_cache`).

```rust
// crates/server-core/src/host/trusted_proxy.rs
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

const MAX_SKEW_SECS: i64 = 60;
const MAX_CONTEXT_BYTES: usize = 8 * 1024;

pub struct TrustedProxyProvider {
    secret: Secret<Vec<u8>>,           // from BIDCAD_HOST_SECRET, Debug = "<redacted>"
    clock: Arc<dyn Clock>,
    seen: Mutex<ReplayCache>,          // signature -> expiry, bounded size
}

#[async_trait::async_trait]
impl HostContextProvider for TrustedProxyProvider {
    async fn resolve(&self, head: &http::request::Parts) -> Result<HostContext, CoreError> {
        let h = &head.headers;
        let ctx_raw = h.get("x-bidcad-context").ok_or(CoreError::Unauthenticated)?.as_bytes();
        let ts_raw = h.get("x-bidcad-timestamp").ok_or(CoreError::Unauthenticated)?;
        let sig_raw = h.get("x-bidcad-signature").ok_or(CoreError::Unauthenticated)?;
        if ctx_raw.len() > MAX_CONTEXT_BYTES { return Err(CoreError::Unauthenticated); }

        let ts: i64 = ts_raw.to_str().ok().and_then(|v| v.parse().ok()).ok_or(CoreError::Unauthenticated)?;
        if (self.clock.now_unix() - ts).abs() > MAX_SKEW_SECS { return Err(CoreError::Unauthenticated); }

        let sig = hex::decode(sig_raw.as_bytes()).map_err(|_| CoreError::Unauthenticated)?;
        let mut mac = Hmac::<Sha256>::new_from_slice(self.secret.expose())
            .map_err(|_| CoreError::Unauthenticated)?;
        mac.update(ts_raw.as_bytes());
        mac.update(b".");
        mac.update(ctx_raw);
        mac.verify_slice(&sig).map_err(|_| CoreError::Unauthenticated)?;   // constant-time compare

        if !self.seen.lock().first_seen(&sig, self.clock.now_unix() + 2 * MAX_SKEW_SECS) {
            return Err(CoreError::Unauthenticated);                         // replay
        }
        let ctx: HostContext = serde_json::from_slice(ctx_raw).map_err(|_| CoreError::Unauthenticated)?;
        if ctx.tenant_id.is_empty() || ctx.project_id.is_empty() || ctx.user_id.is_empty() {
            return Err(CoreError::Unauthenticated);
        }
        Ok(ctx)
    }
}
```
`Mac::verify_slice` already compares in constant time (via `subtle`); if you compare any other secret or digest by hand use `subtle::ConstantTimeEq`, never `==`. Check the signature **before** parsing the JSON. Log the failure reason with the request id, never the headers or the secret.

**Axum extractor** (the only way handlers obtain identity):

```rust
// crates/server-core/src/host/extractor.rs
pub struct HostCtx(pub HostContext);

impl<S: Send + Sync> FromRequestParts<S> for HostCtx {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let provider = parts.extensions.get::<Arc<dyn HostContextProvider>>()
            .cloned().ok_or(ApiError::internal("host provider not installed"))?;
        let ctx = provider.resolve(parts).await.map_err(ApiError::from)?;
        parts.extensions.insert(ctx.clone());          // for tracing/rate limiting/audit
        tracing::Span::current().record("tenant_id", tracing::field::display(&ctx.tenant_id));
        Ok(HostCtx(ctx))
    }
}

// handler
#[utoipa::path(get, path = "/{id}", responses((status = 200, body = DrawingDto), (status = "default", body = Problem)))]
async fn get_drawing(State(s): State<AppState>, HostCtx(ctx): HostCtx, Path(id): Path<Uuid>)
    -> Result<Json<DrawingDto>, ApiError> {
    ctx.require(Permission::Read)?;
    Ok(Json(drawings::get(&s.db, &ctx, id).await?.into()))
}
```
Because the extractor is per-handler, a route cannot be added without deciding its permission: a meta-test fails if a non-health OpenAPI operation does not require `HostCtx` (see section 13).

Other rules:
- Same-origin by design: BidCad sets **no cookies** and needs no CSRF defence; no `Set-Cookie` header may ever be emitted (test asserts it). CORS is off by default; the host proxy serves BidCad under its own origin and API URLs are relative to the UI's `apiBase`.
- `/ws/drawings/{id}` and `/mcp` use the same provider on the upgrade/initial request; user names in presence come from `display_name`. In `local` mode `/mcp` may additionally require a local token from env.
- **Rate limiting** (tower-governor style, key = `tenant_id` + client IP, where the client IP comes from the host proxy's forwarded address only in `trusted-proxy` mode and from the socket otherwise): general API 300/min per key, uploads/convert/plot stricter (e.g. 20/min) plus a concurrency cap per tenant; 429 + `Retry-After`. Requests that fail host-context verification are limited by IP alone (e.g. 30/min) before any JSON parsing.
- **Input caps**: context header 8 KiB, JSON bodies 1 MiB, uploads 512 MiB streamed, filename length and character set validated, `limit` <= 200.
- Security headers on every response: `Strict-Transport-Security`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Permissions-Policy`, CSP (no inline scripts; `frame-ancestors` set from config because the host may embed the workbench as a component; default `'self'`), and optionally **COOP `same-origin` + COEP `require-corp`** for cross-origin isolation. Cross-origin isolation is optional: BidCad must work without SharedArrayBuffer (plan.md §5.9). The reverse proxy may set the same headers; the Axum value is the fallback for the test server.

## 8. Permissions and tenancy

- There are no roles, memberships or sharing links in BidCad. Authorization has exactly two parts, both derived from the `HostContext`:
  1. **Tenancy scoping**: every query is filtered by the workspace of `(ctx.tenant_id, ctx.project_id)`. The workspace row is created on first use (`insert ... on conflict do nothing`). A drawing id from another tenant/project simply is not found (`404`).
  2. **Permission check**: `ctx.require(Permission::X)?` as the first statement of every service entry point, using the permissions the host granted (`Read`, `Write`, `Delete`, `Convert`, `Plot`). Missing permission -> `403`.
  ```rust
  pub async fn rename(db: &PgPool, ctx: &HostContext, id: DrawingId, name: &str) -> Result<Drawing, CoreError> {
      ctx.require(Permission::Write)?;
      let ws = workspaces::ensure(db, ctx).await?;          // scoped by tenant_id + project_id
      // every SQL below also has `where workspace_id = $ws` (defence in depth)
  }
  ```
- Never accept a tenant/project/user id from the request path, query or body: they come only from `HostContext`. Paths carry resource ids only.
- A **permission matrix test** enumerates (permission set x operation) and asserts the expected status; a meta-test walks the OpenAPI operations and fails when a non-health operation has no matrix row.
- Every state-changing call writes an `audit_log` row (tenant_id, project_id, user_id, action, target, request id, ip hash) in the same transaction. `user_id`/`display_name` are copied as opaque strings; BidCad never resolves them.

## 9. OpenAPI → TypeScript client

- Annotate every handler with `#[utoipa::path(...)]` (operation id, tags, `security`, request body, all responses incl. `Problem`), every DTO with `#[derive(Serialize, Deserialize, ToSchema)]`. DTOs are separate from DB rows.
- `bidcad-server --print-openapi > packages/api-client/openapi.json` (also exposed at `/api/v1/openapi.json` in dev). Then `pnpm --filter api-client generate` runs `openapi-typescript` + `openapi-fetch` and writes `src/schema.d.ts` + hooks. Generated files are committed and **never hand-edited**.
- Contract test (gate): regenerate in a temp dir and fail on diff; also assert every route in the router has an OpenAPI entry (`utoipa-axum` `routes!` guarantees it when used consistently — never register a route with plain `.route()` except `/ws` and `/mcp`).
- Breaking changes require a new `/api/v2` or an additive change; renaming an operation id is a breaking change for the TS hooks.

## 10. Observability

- `tracing` spans per request (method, route template via `MatchedPath`, status, request id, tenant id and user id when known); no signatures, secrets, context headers or drawing contents in logs. JSON logs to stdout (`tracing_subscriber::fmt().json()`), filter from `BIDCAD_LOG` (`info,sqlx=warn,tower_http=info`).
- OpenTelemetry OTLP exporter when `BIDCAD_OTLP_ENDPOINT` is set (traces + metrics: request latency histogram, host-context rejections by reason, engine task duration, queue depth, DB pool usage). Exporter failures never affect requests.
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

- Unit tests of services use `#[sqlx::test(migrations = "./migrations")]` when a DB is available; everything else uses in-memory fakes (`FakeClock`, `MemoryStore = object_store::memory::InMemory`).
- Integration tests start a **labelled** Postgres via the repo helper `scripts/test-db.sh up|down` (wraps `docker compose -f docker/compose.yaml --profile test`): image `postgres:18-alpine`, every resource labelled `com.bidcad.project=bidcad`, random host port, `tmpfs` data dir, healthcheck. Test harness reads `BIDCAD_TEST_DATABASE_URL`; if unset the DB tests are skipped with a loud message (not silent pass).
- A test binary `tests/api.rs` builds the router with `bidcad_server_core::router(state, provider)` (a `LocalProvider` for most tests, a `TrustedProxyProvider` with a fixed test secret and `FakeClock` for header tests), drives it with `tower::ServiceExt::oneshot` (no sockets), creates a fresh database per test (`create database test_<uuid>` + migrate) and drops it afterwards. A helper `sign(secret, ts, ctx_json)` produces valid headers.
- **Teardown is mandatory**: `scripts/test-db.sh down` runs `docker compose down -v --remove-orphans` for the labelled project; on any abort run `scripts/cleanup.sh`. Never `docker system prune`, never touch unlabelled containers. Verify with `docker ps --filter label=com.bidcad.project=bidcad` before reporting.
- Test list (minimum per feature): happy path; missing, malformed, wrongly signed, expired (> 60 s skew, past and future) or replayed host-context headers -> 401 and nothing written; permission missing -> 403; other tenant's or other project's resource id -> 404 and never visible in lists; **tenant isolation** (two contexts with different `tenant_id`/`project_id` cannot read, list, download, restore, convert or delete each other's drawings, versions, jobs or blobs; same bytes uploaded by both tenants share a blob but not rows); a `tenant_id` sent in path/query/body is ignored; no `Set-Cookie` on any response; validation 422 with field errors; rate limit 429 keyed by tenant + IP (one tenant exhausting its budget does not throttle another); oversized context header / body -> 4xx; idempotency of retry; hostile input via `proptest` (huge names, NULs, unicode confusables, path traversal in filenames); migration up from empty and from previous schema.
- Run scoped: `scripts/test-scope.sh rust bidcad-server-core` or `scripts/test-scope.sh rust bidcad-server <filter>`.

## 14. Pitfalls

- Holding a DB transaction or connection while awaiting an engine job, upload or external HTTP call → pool starvation.
- Collecting request bodies into memory; unbounded `Json<Vec<_>>`; missing body limits.
- `String` errors, `anyhow` in library crates (use `thiserror`; `anyhow` only in `main`).
- Logging the host secret, signatures or context headers; returning `sqlx::Error` text to clients.
- Comparing signatures or secrets with `==` (use `Mac::verify_slice` / `subtle`); parsing the context JSON before verifying the signature; trusting any tenant/project/user id that does not come from `HostContext`.
- Adding login, sessions, cookies, CSRF tokens, password hashing, users/orgs tables or share links: forbidden by R-33.
- `SELECT *` (use explicit columns so `query!` stays stable); `OFFSET` pagination; missing indexes on new FKs.
- Forgetting `.sqlx` regeneration; editing an applied migration.
- Running `local` mode on a non-loopback address (it has no authentication by design).
- Adding a route without `utoipa::path`, the `HostCtx` extractor, a `ctx.require(..)` call, an audit entry and a permission matrix test row.
- Using `tokio::spawn` for CPU work or `std::thread::sleep` in async code.
- Dependency added without `cargo deny check`/`cargo machete` passing (ask `dependency-manager`).

## 15. Done means
- `scripts/test-scope.sh rust bidcad-server-core` and `... bidcad-server` green (plus DB-backed tests with the labelled Postgres up, then torn down).
- `cargo fmt`, `cargo clippy -p <crate> --all-targets -- -D warnings` clean locally (scoped); `.sqlx` regenerated and committed; OpenAPI + `packages/api-client` regenerated and committed when contracts changed.
- Permission matrix, host-context (401/403), tenant-isolation, hostile-input and error-shape tests included; no secrets or dev data in repo.
- Docker resources with label `com.bidcad.project=bidcad` removed, private `CARGO_TARGET_DIR` deleted, no server process left running; handoff report lists files, commands, results.
- You did **not** run `scripts/gate.sh` (orchestrator only — see `quality-gate`).
