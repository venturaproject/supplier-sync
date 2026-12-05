# Supplier Sync

<p align="center">
  <a href="https://venturaproject.github.io/supplier-sync/">
    <img src="doc/header.png" alt="Supplier Sync — supplier catalog and stock synchronization" width="100%">
  </a>
</p>

[![GitHub Pages](https://img.shields.io/badge/GitHub%20Pages-live-09c9eb?style=flat-square)](https://venturaproject.github.io/supplier-sync/)
[![License: AGPL v3](https://img.shields.io/badge/License-AGPLv3-blue.svg)](LICENSE)

A self-hosted foundation for syncing supplier product and stock data, normalizing
it, and serving the latest catalog to ecommerce systems through an API and
eventually MCP.

The [project landing page](https://venturaproject.github.io/supplier-sync/) is
deployed to GitHub Pages from `main` by the Pages workflow. Configure the
repository’s Pages source as **GitHub Actions** to enable deployment.

## Contents

- [Initial scope](#initial-scope)
- [Architecture](#architecture)
- [Installation](#installation)
  - [Requirements](#requirements)
  - [Quick start](#quick-start)
  - [Configuration and first login](#configuration-and-first-login)
  - [API access](#api-access)
  - [Optional source-token encryption](#optional-source-token-encryption)
  - [Backups](#backups)
- [Known limitations](#known-limitations)
- [Documentation](#documentation)
- [License](#license)

The first development connector uses the public
[DummyJSON Products API](https://dummyjson.com/docs/products) as synthetic test
data. It is not a real supplier integration. DummyJSON prices are treated as
USD for this prototype because the endpoint does not provide a currency field.

## Initial scope

- Configurable source records for the built-in DummyJSON and FakeStore adapters.
  Arbitrary endpoints are not supported. Optional usernames and tokens are
  encrypted at rest; the demo adapters do not currently require credentials.
- Product title, SKU, brand, category, price, and stock synchronization.
- PostgreSQL persistence and a record of each synchronization run.
- User sign-in with Argon2 password hashes and revocable, HTTP-only database
  sessions; persisted API clients can also read the unified catalog with
  short-lived bearer tokens.
- Scheduled PostgreSQL backups with restore verification, checksums, and
  configurable retention.
- Local backoffice view of products, stock, source status, and sync history.
- Paginated read API for ecommerce consumers; MCP integration and provider
  adapters that consume configured credentials are planned follow-up work.

## Architecture

The Rust backend separates domain models, application use cases, HTTP adapters,
and PostgreSQL/provider infrastructure. Provider data is normalized before it
reaches the catalog repository. Product prices are stored as integer minor units;
the application does not use floating-point values for price calculations.

## Installation

### Requirements

- Docker Engine or Docker Desktop.
- Docker Compose v2.

### Quick start

```sh
cp .env.example .env
# Replace the example passwords before starting.
docker compose up --build
```

Open <http://127.0.0.1:8191>.

### Configuration and first login

Set a private `SUPPLIER_SYNC_ADMIN_PASSWORD` of at least 12 characters in `.env`
before starting the stack. The first run creates `SUPPLIER_SYNC_ADMIN_EMAIL` as
the initial administrator; subsequent starts do not overwrite that account's
password. Sign in with those credentials. Administrators can provision
additional user accounts from the backoffice.

The local stack is loopback-bound and intended for development, not production.
Do not expose it to a network or use it with real supplier credentials.

### API access

Catalog reads and synchronization actions require an active user session or an
API bearer token with the `catalog:read` scope. Create API clients from
**Administration → Users and access → API clients**. Exchange the client ID and
one-time secret at `POST /api/v1/auth/token` using JSON fields `client_id` and
`client_secret`. Send the returned access token as
`Authorization: Bearer …` to `GET /api/v1/products`.

### Optional source-token encryption

To save optional source tokens, set `SUPPLIER_SYNC_CREDENTIALS_KEY` in `.env` to
a dedicated 32-byte key encoded as 64 hexadecimal characters. Generate one with
`openssl rand -hex 32` and back it up separately from the database. Without this
key, the API rejects attempts to save a token.

### Backups

The `backup` service runs a verified database backup every 24 hours by default,
retains 30 days, and writes files to `./backups`. Configure it with
`BACKUP_INTERVAL_HOURS`, `BACKUP_RETENTION_DAYS`, and `BACKUP_HOST_DIR`.
To run one backup, set `BACKUP_ONCE=1` and run:

```sh
docker compose run --rm backup
```

## Known limitations

- Only built-in adapters can be configured through the UI; arbitrary endpoints
  are not supported.
- DummyJSON supplies stock; FakeStore does not, so its stock is stored as
  unknown (`null`) rather than assumed to be zero.
- Both demo APIs omit currency; their sample prices are assumed to be USD.
- The demo providers do not currently use the optional saved credentials.
- Sources with synchronization history are retained to preserve run records.
- MCP integration and production deployment hardening remain future work.

## Documentation

- [Project landing page](https://venturaproject.github.io/supplier-sync/)
- [Documentation index](doc/README.md)
- [System architecture](doc/architecture.md)
- [Design principles](doc/design-principles.md)
- [Backend guide](doc/backend.md)
- [Frontend guide](doc/frontend.md)

## License

Licensed under the [GNU Affero General Public License v3.0](LICENSE).
