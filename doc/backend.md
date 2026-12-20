# Backend

This document adapts the backend engineering guidance used in the Tenders
codebase to Supplier Sync. Tenders-only capabilities (such as file processing
and OCR) are not implied to exist here.
See [design-principles.md](design-principles.md) for the detailed DDD/SOLID
rules and review checklist.

## Runtime and target modules

The backend is a Rust 2024 crate. Axum exposes the HTTP API, Tokio runs async
work, SQLx persists to PostgreSQL, and Reqwest implements the built-in supplier
connectors. The current source is one crate; the target is a Cargo workspace
whose package boundaries enforce the inward dependency rule.

```text
backend/
├── Cargo.toml                 workspace root
├── crates/
│   ├── domain/                business model and invariants
│   ├── application/           command/query handlers and ports
│   ├── infrastructure/        Axum, SQLx, provider and security adapters
│   └── server/                binary and composition root
└── migrations/
```

The intended dependency direction is inward: infrastructure implements
application/domain ports; application coordinates use cases; domain models and
rules do not depend on Axum, SQLx, Reqwest, or provider wire schemas. `server`
is the composition root and wires concrete adapters to ports. New source
connectors map upstream data into canonical domain types in the provider
adapter before catalog persistence.

## Remote MCP and OAuth

See [mcp.md](mcp.md) for client setup and endpoint details.

The remote MCP endpoint is `POST /api/mcp` and currently exposes only the
read-only `search_products` tool. Public clients are registered dynamically and
authenticate with OAuth Authorization Code + PKCE (`S256`), opaque bearer
tokens, and refresh-token rotation. Tokens and one-time codes are stored only
as SHA-256 hashes. The `catalog:read` scope is additionally checked against the
account's current permission on authorization, refresh, and every MCP request.

Set `MCP_PUBLIC_URL` to the externally reachable HTTPS origin when deployed
behind a proxy. Discovery uses this configured origin rather than trusting
forwarded host headers. Local development may leave it blank and use the
request origin. No supplier credentials or catalog write operations are exposed
through MCP.

## Application, commands, queries, and repositories

- A command/query handler is an **application use case**, not an Axum handler.
  HTTP handlers only authenticate/extract input, map transport DTOs, call the
  application handler, and map its result to status/headers/response DTOs.
- Commands represent intent and coordinate domain behavior through repository
  ports. Queries expose read operations and may return purpose-built projections.
- Define repository/query ports inward (application/domain); implement them with
  SQLx in infrastructure. Do not expose `PgPool`, SQLx rows/transactions, Axum
  extractors, or HTTP response types to application/domain.
- Use SQLx with explicit SQL and migrations. Do not introduce an ORM. Keep SQL
  and row-to-model mapping inside the relevant persistence adapter.
- Make repository boundaries cohesive around an aggregate or bounded feature;
  avoid a generic CRUD repository and avoid one repository implementation that
  owns every bounded context.
- Keep transaction/concurrency guarantees explicit in the use case and its port;
  infrastructure owns the SQLx transaction mechanics.
- Use CQRS lightly: separate command and query handlers where it improves
  clarity, without requiring event sourcing, duplicate databases, or duplicated
  models for every operation.
- Keep business invariants and canonical catalog concepts in `domain/`.
- Keep SQL, provider protocols, password hashing, token generation, HTTP DTOs,
  and status/cookie decisions in infrastructure.
- Use typed application/repository errors and typed outputs. Do not use database
  error strings or transport JSON as application contracts.
- Add forward-only schema changes under `backend/migrations/`.
- Test domain invariants without I/O, application behavior with fakes, and
  adapters/HTTP behavior with integration tests.

The current implementation does not yet have these Cargo package boundaries;
the architecture audit tracks the migration. See [architecture.md](architecture.md)
for current gaps and incremental priorities.

## HTTP surface

The canonical routes are declared in `backend/src/infrastructure/http.rs`:

- `/api/v1/auth/*` — browser login/session, password/avatar, API clients, and
  OAuth-style client token issuance.
- `/api/v1/admin/*` — users, roles, permissions, assignments, and activity.
- `/api/v1/sources*`, `/api/v1/sync-runs`, `/api/v1/products` — supplier source
  configuration, synchronization history, and paginated catalog reads.
- `/api/v1/product-alerts` — recent price/stock alert projection, protected by
  `catalog:read`.
- `/api/v1/sources/{provider}/sync` — trigger a built-in supplier synchronization.
- `/api/v1/health` — API health endpoint.

Authentication and permissions must be enforced by the API. Frontend navigation
guards are usability features, not security controls.

## Storage and background work

PostgreSQL is required by the current server binary. SQLx migrations run during
startup; the initial administrator is ensured from environment configuration.
The server composition root wires the services and starts the catalog's
scheduled synchronization loop. Database backups are handled by the separate
Compose backup service and should be tested with restore procedures.

## Synchronization reliability

Each running synchronization has a five-minute database lease. The partial
unique index still prevents overlapping runs for one source; after a lease
expires, the scheduler marks the orphaned run failed before considering a
replacement. Product upserts and the successful run state/counts commit in one
transaction, so a failed catalog write cannot leave a successful run or partial
catalog updates. Fetch and persistence failures are recorded as failed runs;
if the process or database is unavailable before that update, lease expiry
provides recovery.

Scheduled failures retry at most three total attempts, with one- and five-minute
backoffs. After the third failure, the normal source schedule applies. A
manual-only source still receives those bounded retries. The scheduler processes
at most four due sources concurrently; per-source exclusion remains enforced by
PostgreSQL, including across server processes.

Successful runs report the raw fetched count and counts of distinct supplier
product identities created, updated, or unchanged. The history page derives
duration from the run start and finish timestamps. Existing runs keep null
change counts because those values were not recorded before this migration.

Product prices are represented as integer minor units. A provider with no stock
field must preserve unknown stock as `null`, not invent a zero value. The
DummyJSON/FakeStore currency assumption is demo-only USD.

Price and stock observations are appended to `supplier_product_changes` in the
same transaction as the catalog upsert by a PostgreSQL trigger. New products get
an initial observation; the migration also adds a baseline for existing
products, since older changes cannot be reconstructed. The authenticated
`GET /api/v1/products/{id}/history` query returns the latest observations. See
[product-intelligence.md](product-intelligence.md) for user-facing behavior and
limitations.

## Supplier response limits

Treat supplier responses as untrusted input. Enforce a maximum response-body
size while streaming bytes, before JSON deserialization; checking `Content-Length`
or product counts only after parsing is not sufficient because the body may be
chunked or oversized. Keep existing request timeouts and bound pagination and
product counts as well. Add tests proving the byte limit rejects oversized
responses without appending the over-limit chunk.

Optional source tokens are encrypted with AES-256-GCM before being persisted.
Set `SUPPLIER_SYNC_CREDENTIALS_KEY` to a dedicated 32-byte key encoded as
64 hexadecimal characters to save a token; generate one with
`openssl rand -hex 32`. Back it up separately. In-place key rotation is not
implemented; changing the key makes existing ciphertext unusable. The current
public demo providers do not consume credentials.

## Commands

From `backend/`:

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo audit --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2023-0071
```

The product-history PostgreSQL integration test uses a transaction and rolls
back its temporary schema. It also checks the run-reliability migration's lease
backfill. Run it against a disposable/test database with:

```bash
TEST_DATABASE_URL=postgres://... cargo test --test product_change_history
```

Without `TEST_DATABASE_URL`, that database-backed test is skipped; application
use-case tests remain part of the ordinary `cargo test` run.

The audit exclusions above apply only to `libsqlite3-sys` and `rsa`, which are
present in SQLx's lockfile through its optional SQLite/MySQL adapters. This
application enables only SQLx/PostgreSQL; verify that with `cargo tree` before
retaining these exclusions, and review them if SQLx features change.
