# Real OIDC provider

A standards-based OIDC provider used for tenant SSO interoperability tests.
It exposes discovery, authorization code + PKCE, token, userinfo and the
provider's login/consent UI.

```bash
cd tests/e2e/real-idp
npm install
npm start
```

Provider: `http://127.0.0.1:19090`

Client:
- `client_id`: `skillgarden-real`
- `client_secret`: `real-secret`
- redirect URI: `http://127.0.0.1:8080/api/v1/auth/sso/oidc/callback`

Configure the `default` tenant with this issuer and client, then use the
SkillGarden login page → **Real OIDC**:

```bash
curl -X PUT http://127.0.0.1:8080/api/v1/tenants/<tenant-id>/idp/oidc \
  -H "Authorization: Bearer <admin-jwt>" \
  -H 'Content-Type: application/json' \
  -d '{"enabled":true,"config":{"issuer":"http://127.0.0.1:19090","client_id":"skillgarden-real","display_name":"Real OIDC","redirect_uri":"http://127.0.0.1:8080/api/v1/auth/sso/oidc/callback","scopes":"openid email profile"},"client_secret":"real-secret"}'
```

The provider uses in-memory state and development keys; it is an
interoperability test fixture, not a production IdP.
