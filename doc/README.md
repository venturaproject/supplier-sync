# Supplier Sync — project documentation

Supplier Sync is a self-hosted supplier product-catalog and stock
synchronization foundation. This documentation is published through GitHub Pages
from this directory and complements the setup guide in the repository README.

## Documents

- [Project landing page](index.html) — product overview and links to the technical
  references.
- [System architecture](architecture.md) — components, dependency boundaries,
  request flows, and known gaps.
- [Design principles](design-principles.md) — DDD, SOLID, Clean Architecture,
  repositories, and CQRS-lite.
- [Backend](backend.md) — Rust layers, SQLx persistence, migrations, and checks.
- [Frontend](frontend.md) — React structure, API boundaries, and UI conventions.
- [Supplier Intelligence](product-intelligence.md) — price/availability history,
  API behavior, data limits, and possible next steps.

The Pages workflow deploys `doc/` on pushes to `main`. Enable GitHub Pages with
**GitHub Actions** as the repository’s deployment source.
