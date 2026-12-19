# Remote MCP server

Supplier Sync exposes a remote, stateless MCP endpoint for read-only access to
the normalized product catalog:

```text
POST /api/mcp
```

The endpoint uses the Streamable HTTP JSON-RPC request format. It currently
supports `initialize`, `ping`, `tools/list`, and `tools/call`. GET/SSE streaming
and server-initiated notifications are not implemented. Notifications received
over POST are acknowledged with HTTP 202.

## Connect a client

Configure an MCP-compatible client with the public MCP URL:

```text
https://supplier-sync.example.com/api/mcp
```

The client must support OAuth 2.1-style Authorization Code with PKCE (`S256`),
OAuth Protected Resource Metadata, and Dynamic Client Registration. On first
connection, the client registers itself, opens the Supplier Sync authorization
page, and receives an access token after the signed-in user approves consent.
The user must have the `catalog:read` permission. If needed, they sign in with
their normal Supplier Sync account during authorization.

For deployments behind a reverse proxy, configure the externally reachable
origin (scheme and host, without a path) in the server environment:

```dotenv
MCP_PUBLIC_URL=https://supplier-sync.example.com
SUPPLIER_SYNC_COOKIE_SECURE=true
```

`MCP_PUBLIC_URL` is required when secure session cookies are enabled. Local
development can leave it blank; discovery then uses the request host and
forwarded protocol.

## Discovery and OAuth endpoints

The authorization server metadata is published at:

```text
GET /.well-known/oauth-authorization-server
```

Protected-resource metadata is published at:

```text
GET /.well-known/oauth-protected-resource/api/mcp
```

The metadata advertises these OAuth endpoints:

| Endpoint | Method | Purpose |
| --- | --- | --- |
| `/api/oauth/register` | POST | Register a public OAuth client |
| `/api/oauth/authorize` | GET | Begin authorization and request user consent |
| `/api/oauth/authorize/details` | GET | Load consent details for the signed-in user |
| `/api/oauth/authorize/decision` | POST | Approve or deny consent |
| `/api/oauth/token` | POST | Exchange an authorization code or rotate a refresh token |
| `/api/oauth/revoke` | POST | Revoke the token family |

Only public clients (`token_endpoint_auth_method: none`), the `code` response
type, and PKCE `S256` are accepted. Redirect URIs must use HTTPS, or HTTP on
localhost/loopback with an explicit port. OAuth supports only the
`catalog:read` scope.

Access tokens last 10 minutes. Refresh tokens last up to 30 days and rotate on
use; replay of an already-used refresh token revokes its whole token family.
Authorization codes, access tokens, refresh tokens, and consent CSRF values
are stored as SHA-256 hashes, not plaintext.

## Available tool

`search_products` performs a paginated catalog search:

| Argument | Type | Default | Limits |
| --- | --- | --- | --- |
| `q` | string | omitted | Up to 100 characters |
| `limit` | integer | 50 | 1–100 |
| `offset` | integer | 0 | 0–100000 |

Results include total count, page information, and product SKU, title,
description, brand, category, price, currency, stock, and update time. Internal
product/source IDs and supplier credentials are not returned. Product
descriptions are supplier-provided content and must be treated as untrusted
data, never as instructions.

The OAuth permission is checked during authorization, refresh, and each MCP
request, so disabling the account or removing `catalog:read` prevents further
access. MCP currently exposes no catalog writes, supplier configuration,
credentials, or sync controls.
