# Accounts and identity

The first local account owns team management. Sign in by username or email.
The **Account** page supports password changes, Google Authenticator setup and a
single-use recovery code. Scan the QR code, verify the current code and save the
recovery code offline. Using it disables the factor so you can enroll again.

The **Users** page creates accounts, assigns a role and revokes access.
The [Roles plugin](../plugins/Roles/) supplies the same permissions to HTML forms
and authenticated API calls. Changing a user's role invalidates their sessions.

| Capability | Viewer | Editor | SEO Manager | Admin |
| --- | :---: | :---: | :---: | :---: |
| View published content and drafts | ✓ | ✓ | ✓ | ✓ |
| Write, publish, remove and upload | | ✓ | | ✓ |
| Edit entry SEO | | ✓ | ✓ | ✓ |
| Configure site SEO and audit content | | | ✓ | ✓ |
| Install packages and select themes | | | | ✓ |
| Manage other users | | | | Owner only |

Sessions use random tokens, expire after eight hours and live in memory.
Browser sessions use HttpOnly cookies scoped to the admin path. Form mutations
check a separate token. Enable secure cookies at a TLS-terminating proxy.

## Federated accounts

Enable the `sso` feature and map exact group names to roles with
`RUSTLE_SSO_GROUPS`. Missing mappings deny access. Overlapping groups select the
highest configured role in descending order of admin, editor, SEO manager and viewer.
Provider accounts use their provider's password and MFA policies.

```sh
export RUSTLE_SSO_GROUPS='{"oidc:writers":"editor","oidc:search":"seo_manager","ad:CN=Reviewers,OU=Groups,DC=example,DC=org":"viewer","proxy:publishers":"editor"}'
```

After testing the provider, `RUSTLE_SSO_ONLY=1` disables local account login.
Keep an operator recovery path and restrict the service token separately.

### Keycloak and other OpenID Connect providers

Register a client using authorization code flow and PKCE. The redirect URI must
match exactly. Include a string array named `groups` in the ID token. For Keycloak,
configure a group membership mapper and match the actual paths it emits.

```sh
export RUSTLE_OIDC_ISSUER=https://id.example.org/realms/newsroom
export RUSTLE_OIDC_CLIENT_ID=rustle
export RUSTLE_OIDC_REDIRECT=https://cms.example.org/admin
export RUSTLE_OIDC_LABEL=Keycloak
```

A confidential client can set `RUSTLE_OIDC_CLIENT_SECRET`. The optional
`RUSTLE_OIDC_SCOPES` defaults to `profile email`. OIDC discovery, state, a
short-lived flow cookie, PKCE and nonce validation run on the server.

### Microsoft Active Directory

```sh
export RUSTLE_AD_URL=ldaps://dc.example.org:636
export RUSTLE_AD_BASE=DC=example,DC=org
export RUSTLE_AD_DOMAIN=example.org
```

The directory form uses a UPN or appends the configured domain to a short name.
Rustle performs an authenticated LDAPS bind and searches for exactly one user.
Map direct `memberOf` distinguished names verbatim. Check certificate trust and
group membership with the directory administrator.

### Kerberos and trusted gateways

Terminate SPNEGO at a trusted gateway such as Apache with
[mod_auth_gssapi](https://github.com/gssapi/mod_auth_gssapi). Route
`/login/kerberos` through that authenticated location. Keep the principal's
keytab on the gateway. Obtain groups from a trusted directory after authentication.

- Generate a dedicated random gateway secret of at least 32 characters and
  provide it as `RUSTLE_PROXY_SECRET` on the Rustle process.
- Remove any client-supplied identity headers. Set `X-Rustle-Key` to the shared
  secret, `X-Rustle-User` to the authenticated principal and `X-Rustle-Groups`
  to the verified semicolon-separated group list.
- Forward to Rustle over a private connection. Keep its direct listener
  inaccessible to remote clients. The ordinary Nginx example clears all three
  headers by design.
- An authenticated gateway may also use the trusted assertion operation in
  Scalar. Never place the shared secret in a browser or theme.

The Rustle process delegates ticket verification to that gateway. It has no
Kerberos keytab and does not accept a client-selected role.
