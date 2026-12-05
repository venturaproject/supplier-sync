# Agent instructions

## Working rules

- Follow the most specific `AGENTS.md` that applies to the files being changed;
  more local instructions supplement these repository rules.
- Keep changes within the requested scope. Avoid unrelated refactors and review
  the final diff for accidental changes.
- Read the backend or frontend guides below only when changing that area. For
  other work, consult only the relevant documentation.
- Treat the linked guides as the source of truth; do not duplicate their detailed
  conventions here.

Before making backend changes, read:

- `doc/backend.md` for backend rules and verification commands.
- `doc/architecture.md` for the target dependency structure and current gaps.
- `doc/design-principles.md` for the DDD/SOLID/Clean Architecture review standard.

Before making frontend changes, read:

- `doc/frontend.md` for frontend structure, shared UI conventions, and verification commands.

## Backend architecture rules

- Preserve the dependency direction: `domain` ← `application` ←
  `infrastructure`; the `server` composition root wires implementations.
- Treat the current crate/module layout as transitional. The target is a Cargo
  workspace with separate `domain`, `application`, `infrastructure`, and
  `server` packages. Do not add new cross-layer coupling while migrating.
- Put command and query handlers/use cases in `application`. Axum handlers are
  transport adapters only; they authenticate/map input, invoke a use case, and
  map typed results to HTTP responses.
- Define repository and query ports inward. Implement persistence with explicit
  SQLx in `infrastructure`; do not introduce an ORM or let SQLx/Axum types leak
  into application/domain.
- Keep repositories cohesive around aggregates or bounded features. Avoid
  generic CRUD repositories and all-purpose repository implementations.
- Use CQRS-lite where it improves command/query clarity. Do not add event
  sourcing or separate read databases without a demonstrated requirement.
- Keep provider DTOs/protocols in adapters and map them to canonical domain
  concepts at the boundary.
- Use typed errors and results for expected outcomes; do not branch on database
  error strings or pass transport JSON values through application contracts.
- Preserve public HTTP contracts, authorization, transaction semantics, and
  data invariants unless the task explicitly changes them.
- Add/update domain tests for invariants, application tests with fake ports, and
  adapter/HTTP integration tests for persistence and transport behavior.
- Run `cargo fmt --check`, `cargo test`, and
  `cargo clippy --all-targets --all-features -- -D warnings` from `backend/`.

These are architectural rules for incremental work, not permission to perform a
large rewrite unrelated to the requested change. Update the docs and tests when
an intentional architectural exception is introduced.

## Frontend UI rules

- Prefer the shared shadcn-style primitives in `frontend/src/components/ui/`.
- Keep form typography consistent: titles 18 px, labels/control text 14 px,
  helper text 12 px; align labels with their controls and use compact spacing.
- Use readable 13–14 px button text. Avoid browser-default heading sizing and
  one-off inline typography.
- Do not use semantic `<footer>` for dialog action rows: the legacy global
  footer styling adds a large separator/margin and tiny monospace typography.
  Use a neutral container instead.
- Keep dialogs responsive with bounded height and internal scrolling; check
  light/dark themes and narrow layouts.
- Run frontend lint and build after UI changes.
