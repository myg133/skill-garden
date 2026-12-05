# Tenant SSO and SCIM

Tenant administrators configure identity providers and user provisioning in
**Tenant detail → Single Sign-On & SCIM**. Provider secrets are encrypted with
`SKILLGARDEN_SECRETS_KEY` (or the JWT-secret fallback) before storage; the API
returns only `has_secret`.

## Provider configuration

`PUT /api/v1/tenants/:tenant_id/idp/:provider` (tenant admin or super admin)

```json
{
  "enabled": true,
  "config": {
    "issuer": "https://idp.example.com",
    "authorization_endpoint": "https://idp.example.com/authorize",
    "token_endpoint": "https://idp.example.com/token",
    "userinfo_endpoint": "https://idp.example.com/userinfo",
    "jwks_uri": "https://idp.example.com/jwks",
    "client_id": "skillgarden",
    "redirect_uri": "https://skills.example.com/api/v1/auth/sso/oidc/callback",
    "scopes": "openid email profile",
    "display_name": "Company SSO"
  },
  "client_secret": "write-only"
}
```

- `oidc`: endpoints may be discovered from `issuer`; PKCE S256 and a
  single-use DB-backed state are mandatory. If `userinfo_endpoint` is absent the
  ID token is verified against `jwks_uri`, including issuer, audience, expiry
  and nonce.
- `oauth2`: same authorization-code + PKCE flow; configure `userinfo_endpoint`
  or return an `id_token`.
- `saml`: `idp_entity_id`, `idp_sso_url`, `idp_cert` (PEM) and optional
  `sp_entity_id` / `saml_email_attribute`. Responses are verified by `risaml`
  against the IdP certificate, including signature, issuer, destination,
  audience, bearer recipient, time window and `InResponseTo`.

Public provider discovery: `GET /api/v1/auth/sso/providers?tenant=default`.
The login UI reads this and shows the configured providers.

## Flow endpoints

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/v1/auth/sso/:provider/start?tenant=:slug&redirect_to=/login` | Start OIDC/OAuth2 (302) |
| GET | `/api/v1/auth/sso/:provider/callback` | Authorization-code callback |
| GET | `/api/v1/auth/sso/saml/:slug/metadata` | SP metadata XML |
| GET | `/api/v1/auth/sso/saml/:slug/start` | Start SAML AuthnRequest (302) |
| POST | `/api/v1/auth/sso/saml/:slug/acs` | SAML assertion consumer |

`redirect_to` accepts only a same-origin absolute path starting with `/`.
Successful login redirects with `?token=<JWT>`; the SPA removes the token from
the address bar after storing it.

## SCIM 2.0

`PUT /api/v1/tenants/:id/scim` with `{"enabled":true}`, then
`POST /api/v1/tenants/:id/scim/token` returns a token once. Base URL:

```text
{public_url}/scim/v2/{tenant_slug}
```

Bearer SCIM tokens are compared by SHA-256 hash and scoped to one tenant.
Supported endpoints: `ServiceProviderConfig`, `ResourceTypes`, `Users`
(create/get/replace/patch/delete/list/filter/pagination) and `Groups`
(create/get/replace/patch/delete/list). Users map to tenant members and
identities via `tenant_external_mappings`; groups map to tenant organizations
and direct organization memberships.

SCIM list filters support `attr eq "value"` for `userName`, `externalId` and
`displayName`; `startIndex`/`count` are honored with a 1000-item cap.

## Tests

```bash
deno run --allow-net --allow-env tests/e2e/sso_scim_e2e.ts
```

The test starts its own OIDC provider, completes the PKCE flow, verifies the
issued session, then exercises SCIM user/group provisioning and cleanup.
