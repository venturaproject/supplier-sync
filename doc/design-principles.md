# Design principles: DDD, SOLID, and Clean Architecture

This is the design review standard for Supplier Sync backend changes. It
describes the target and known gaps; a boundary is not considered enforced
merely because a document or folder describes it.

## Dependency rule and layers

Dependencies point inward:

```text
Axum / PostgreSQL / SQLx / supplier HTTP adapters
                      │
                      ▼
             application use cases
                      │
                      ▼
       domain model, policies, invariants
```

- **Domain** owns the business language, canonical catalog concepts, identity
  rules, value objects, and invariants. It must not depend on Axum, SQLx,
  Reqwest, PostgreSQL records, or provider schemas.
- **Application** owns command/query handlers, use-case validation, permission
  orchestration, transaction intent, and coordination of ports. It does not own
  SQL, HTTP, cookies, or provider protocols.
- **Infrastructure** owns Axum, SQLx, migrations, provider HTTP clients,
  password hashing, encryption, serialization, and transport/persistence
  mapping.
- **Server/bootstrap** is the composition root. It chooses implementations and
  wires them to inward-facing ports.

The current backend is one Cargo package with these areas represented as
modules. The target is a Cargo workspace with `domain`, `application`,
`infrastructure`, and `server` packages so Cargo enforces more of this boundary.
Until then, do not add dependencies that point outward from domain/application.

Avoid a generic `shared` layer for unrelated concepts. Organize around Supplier
Sync's bounded areas—catalog/synchronization, identity/access, and API clients—
using the vocabulary of each area.

## SOLID in practice

- **Single responsibility:** HTTP routing/transport, use-case orchestration,
  domain policy, SQL persistence, and provider integration have distinct
  owners. Split modules that change for unrelated reasons.
- **Open/closed:** add a supplier connector behind the provider port and map its
  schema to canonical products; do not make catalog use cases branch on
  provider-specific JSON.
- **Liskov substitution:** all provider and repository implementations must
  honor the same documented contracts, errors, idempotency, and unknown-data
  semantics.
- **Interface segregation:** define small ports for the capability a use case
  needs; do not pass an all-purpose repository to every handler.
- **Dependency inversion:** application/domain policy depends on abstractions;
  SQLx, Axum, and Reqwest implementations are injected by the composition root.

Do not introduce abstractions without a real boundary or multiple meaningful
implementations. SOLID is a guide to cohesion and dependency direction, not a
requirement to create an interface for every function.

## Commands, queries, and HTTP handlers

Use CQRS lightly: separate write intent from read operations when it clarifies
behavior, while keeping one PostgreSQL database and avoiding event sourcing or
duplicated read stores without a demonstrated need.

- A **command handler** is an application use case that validates intent,
  invokes domain policy, and persists state through ports.
- A **query handler** is an application use case that returns a purpose-built
  read model without mutating state. Filtering, sorting, pagination, and
  dashboard projections may use focused query ports.
- An **Axum handler** is an infrastructure adapter, not an application handler.
  It authenticates/parses transport input, maps to one command/query, invokes
  it, and maps typed results to HTTP status, headers, and DTOs.
- Keep authorization enforcement server-side. UI route guards do not replace
  permission checks in the backend.
- Do not force simple reads through aggregate-loading repositories if a focused
  read query is clearer and more efficient.

## Repository pattern and SQLx

Use repositories to load and save **domain aggregates**, not as generic wrappers
around every SQL statement.

- Define repository ports inward in terms of domain concepts and identifiers.
  Do not expose `PgPool`, SQLx rows/transactions, table names, or JSONB through
  those ports.
- Implement ports in infrastructure. SQLx with explicit SQL and forward-only
  migrations is the persistence choice; do not add an ORM.
- Keep SQL, row mapping, and persistence-specific error conversion inside the
  adapter.
- Make repository boundaries cohesive around an aggregate or bounded feature.
  Avoid one repository per table and avoid all-purpose repositories.
- Put invariants in domain/application policy, not solely in repository code or
  database triggers.
- Define transaction guarantees at the use-case boundary; infrastructure owns
  SQLx transaction mechanics. Do not hold a DB transaction open during supplier
  network calls.
- Use focused query ports for read projections and reference/catalog queries
  that do not need aggregate persistence behavior.

## Supplier connector contract

- A connector is an anti-corruption adapter. It parses its external schema and
  maps it into canonical domain types before persistence.
- Preserve upstream provider key and stable external product identity.
- Preserve meaningful distinctions such as unknown stock (`null`) versus zero;
  do not invent facts to fill missing provider fields.
- Sync writes must be idempotent for a stable `(source, external_id)` identity.
- Bound response sizes, page counts, timeouts, and total product counts.
- A failed provider call must be visible in sync history; never report success
  for an incomplete fetch.
- Add provider fixtures/contract tests and mapping tests for each connector.
- Keep credentials out of logs and API responses. Source tokens are encrypted at
  rest; provider adapters should only use credentials when their contract
  requires them.

## Transactions and side effects

- Keep writes that establish one business result atomic.
- Use idempotency and unique constraints for retried sync/upsert behavior.
- Do not add an inbox to ordinary pull-based HTTP operations without a durable
  message identity and redelivery problem.
- Add an outbox if a committed change must later trigger an external effect such
  as webhook/email/queue publication. Persist domain state and outbox intent in
  the same transaction, then relay with bounded retries.
- Do not claim exactly-once delivery across systems. Design for at-least-once
  delivery and idempotent consumers.
- Current Supplier Sync pull-based provider synchronization and database-only
  effects do not require inbox/outbox infrastructure by default.

## Errors and boundary models

- Use typed application errors for expected outcomes (invalid input, conflict,
  not found, forbidden, provider failure).
- Do not detect business outcomes by comparing database error strings.
- Do not use `serde_json::Value` as a substitute for a stable application
  contract when the shape is known.
- Keep request/response DTOs, provider payloads, and SQL row models separate
  from domain entities; map them at their respective boundaries.
- Do not return secrets in read models. For tokens, return only presence/status;
  reveal or accept the raw secret only through the intended write flow.

## Testing and review checklist

Test at the boundary that owns the behavior:

1. Domain unit tests for invariants, value objects, money/stock semantics, and
   identity rules.
2. Application tests with fake ports for command/query orchestration, auth,
   authorization, and failure paths.
3. Adapter contract/integration tests for SQL mappings, transactions,
   idempotency, provider parsing, and encryption.
4. HTTP tests for auth, permission checks, request validation, status codes, and
   response mapping.
5. Frontend build/tests for loading/error/empty states, localization, and safe
   credential handling.

Before merging, ask:

- Do dependencies point inward?
- Is each business operation represented by a clear application use case?
- Are HTTP handlers transport-only?
- Are repository ports cohesive and free of SQLx/transport types?
- Is a query projection simpler than loading a full aggregate?
- Are transaction, retry, and idempotency boundaries explicit?
- Are provider identity and unknown values preserved?
- Are secrets encrypted and excluded from logs/responses?
- Have architectural exceptions and remaining gaps been recorded?

## Known conformance gaps

These are migration targets, not approved exceptions:

| Area | Current state | Target |
| --- | --- | --- |
| Package boundaries | One Cargo package with domain/application/infrastructure modules | Workspace crates that enforce allowed dependencies |
| HTTP adapter | Routing, DTOs, auth extraction, and handlers are concentrated in `infrastructure/http.rs` | Route composition plus thin API-area handlers invoking application use cases |
| Persistence | `PostgresCatalogRepository` handles catalog, auth/RBAC, and API clients in `infrastructure/persistence.rs` | Cohesive SQLx adapters per bounded area, sharing the pool as needed |
| Application handlers | Services exist, but command/query handler boundaries are not yet consistent | Explicit use-case handlers with focused ports and typed results |
| Application contracts | Catalog repository/provider ports use typed errors; auth, API-client, and MCP OAuth ports still use `anyhow`; known activity/token shapes also cross layers as JSON values | Typed expected errors and typed outputs, with DTO conversion at infrastructure |
| Repository errors | Catalog outcomes are typed; some auth/API-client/MCP conflict or not-found outcomes are still detected from strings | Typed repository errors mapped to typed application errors |
| Provider auth | Optional source credentials can be encrypted and stored; public demo providers do not consume them | Connector-specific credential behavior only when a real provider contract needs it |

Refactor incrementally behind existing HTTP contracts. Add tests before moving
behavior and preserve authorization, transaction semantics, and catalog data
invariants.
