# Supplier Sync architecture

See [design-principles.md](design-principles.md) for the backend architecture
rules, repository/CQRS guidance, SOLID interpretation, and testing checklist.

## System overview

Supplier Sync is a React SPA backed by a Rust HTTP service. Nginx is the
development edge entrypoint; it proxies browser requests to Vite and API
requests to Axum. PostgreSQL stores users, access control, supplier sources,
products, product-change history, API clients, and sync history. The in-app
product-alert feed is a read projection over product-change history. The Compose
backup service writes database backups to a host-mounted directory.

```text
Browser ──► Nginx ──┬──► React/Vite SPA
                    └──► Axum API ──► PostgreSQL
                             │
                             └──► DummyJSON / FakeStore

Backup service ─────────────────► PostgreSQL + backup volume
```

The Compose stack binds its HTTP port to loopback by default and is a
development prototype; deployment exposure and secrets must be reviewed before
using it on a network.

## Backend boundaries

```text
server (composition root)
  ├── HTTP / SQLx / provider adapters ──► application ──► domain
  └── selects concrete adapter implementations for inward ports
```

- **Domain:** canonical products, sources, sync runs, and API-client concepts.
- **Application:** authentication, authorization, catalog, and API-client
  workflows; depends on ports rather than concrete adapters.
- **Infrastructure:** Axum, PostgreSQL, provider HTTP clients, password hashing,
  and session-token generation.
- **Composition root:** the target `server` crate constructs adapters/services
  and hands ready-to-use handlers to the HTTP router. Today this is
  `backend/src/main.rs`.

Supplier connectors are anti-corruption adapters: they parse provider-specific
responses, validate/map them into normalized products, and preserve upstream
identity. The catalog is the canonical representation, not a copy of any one
provider's schema.

## Main request flows

### Catalog read

1. Nginx forwards the request to Axum.
2. The HTTP handler authenticates the session or bearer token, maps the request
   to an application query, and invokes its handler.
3. The query handler validates inputs and calls a read port.
4. The SQLx adapter executes explicit SQL and returns domain/read-model data;
   the HTTP adapter maps it to the API response.

### Catalog command

1. The HTTP adapter authenticates/authorizes and maps the request to a command.
2. An application command handler validates the use-case input and coordinates
   domain rules through repository ports.
3. The SQLx adapter persists the change, with transaction boundaries defined by
   the use case contract.
4. The HTTP adapter maps the typed result to the existing API status and DTO.

### Supplier synchronization

1. A user with the required permission requests a provider sync, or the
   application scheduler finds a due enabled source.
2. PostgreSQL atomically claims the source and grants the run a five-minute
   lease. Scheduled work is bounded to four concurrent sources.
3. The provider adapter fetches bounded pages and maps them to normalized
   products.
4. The repository upserts products, records created/updated/unchanged counts,
   and marks success in one transaction. Fetch/write failures are recorded and
   retried with bounded backoff; expired leases recover abandoned runs.

### Authentication

Browser sessions are stored server-side and represented to the browser by
HttpOnly cookies. API-client secrets and bearer tokens are stored as hashes.
Role/permission enforcement remains server-side; UI-only route checks are not
authorization.

## Persistence

PostgreSQL migrations live in `backend/migrations/`. Domain data, users/RBAC,
API clients, sessions, avatars, and synchronization records are durable there.
Optional source tokens are encrypted at rest with AES-256-GCM; the encryption
key is an independent server secret and is never stored in the database.
Backups are managed by the independent Compose backup service; database backup
and restore must be treated as operational workflows, not application storage.

## Current architecture audit

The project has recognizable domain, application, and infrastructure modules,
and concrete adapter construction now lives in `main.rs`. These are module
conventions inside one Cargo package, not yet compiler-enforced workspace
boundaries. The intended target is a Cargo workspace with `domain`,
`application`, `infrastructure`, and `server` packages. Remaining deviations
from the reference principles are tracked as incremental work:

1. `infrastructure/http.rs` contains routing, transport DTOs, authentication
   extraction, and handlers in one large module. Split it by API area and keep
   HTTP handlers as thin mapping/invocation adapters over application command
   and query handlers.
2. `infrastructure/persistence.rs` is a single PostgreSQL adapter for catalog,
   authentication, RBAC, and API clients. Split adapters by bounded area while
   allowing a shared pool.
3. `application/auth.rs` contains serialized account/access response models and
   exposes activity as `serde_json::Value`; separate transport DTO conversion
   from use-case/domain results.
4. Catalog repository/provider ports now use typed errors, but authentication,
   API-client, and MCP OAuth ports still expose `anyhow::Result`; some of those
   workflows also identify expected outcomes from error strings. Migrate those
   remaining boundaries incrementally to typed repository/application errors.
5. `PostgresCatalogRepository` is also used as the auth and API-client adapter.
   Introduce narrower adapter types/ports during the persistence split.
6. Command/query handler types and cohesive query ports are not yet modeled
   consistently. Introduce CQRS-lite by use case; do not add event sourcing or
   a generic CRUD abstraction.

These are maintainability and testability concerns, not a reason for a
high-risk all-at-once rewrite. Preserve API contracts, authorization, and
transaction behavior while addressing them.

## Quality checks

Run `cargo fmt --check`, `cargo test`, and
`cargo clippy --all-targets --all-features -- -D warnings` from `backend/`.
