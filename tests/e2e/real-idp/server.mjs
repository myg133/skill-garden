import http from 'node:http';
import Provider from 'oidc-provider';

const issuer = 'http://127.0.0.1:19090';
const clientId = 'skillgarden-real';
const clientSecret = 'real-secret';

const provider = new Provider(issuer, {
  clients: [{
    client_id: clientId,
    client_secret: clientSecret,
    redirect_uris: ['http://127.0.0.1:8080/api/v1/auth/sso/oidc/callback'],
    grant_types: ['authorization_code', 'refresh_token'],
    response_types: ['code'],
    token_endpoint_auth_method: 'client_secret_post',
  }],
  pkce: { required: () => true },
  features: { devInteractions: { enabled: true } },
  claims: {
    openid: ['sub'],
    email: ['email', 'email_verified'],
    profile: ['name', 'preferred_username'],
  },
  findAccount: async (_ctx, id) => ({
    accountId: id,
    async claims() {
      return {
        sub: id,
        email: 'real.user@example.com',
        email_verified: true,
        name: 'Real IdP User',
        preferred_username: 'realuser',
      };
    },
  }),
  cookies: { keys: ['real-idp-cookie-key-0123456789'] },
});

const callback = provider.callback();
const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, issuer);
  callback(req, res);
});

server.listen(19090, '127.0.0.1', () => console.log('real-oidc-idp listening on 19090'));
