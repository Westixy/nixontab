# Accounts

**Status:** partial (no SSO, no password reset, no rate limit)
**Code:** `server/src/secrets.rs` (`create_user`, `auth`, `register`, `login`, `logout`), `server/src/api.rs`, `ui/src/vault.ts`, `shell/src/desk.rs` (`view_me`: Réglages › Moi)

## Index
<!-- index -->
- L20: TL;DR
- L28: Technical documentation
- L59: Dependencies
- L64: Known problems
- L72: TODO
- L80: Tests
  - L82: Covered
  - L89: Covered (admin)
  - L93: Not covered

<!-- /index -->

## TL;DR

Every browser starts with an **anonymous user** (an id and a bearer token in
localStorage). The user can **create an account** (username + password,
argon2id) to keep the same user on other browsers, where they **sign in** (a
new token). Each user has their own age key, secrets, module configuration,
data disk and saved session.

## Technical documentation

- `POST /api/session`: with a valid token, the user; without, a new
  anonymous user (and its token, shown once). Token: `<id>.<secret>`; the
  server keeps sha256(secret) (`token_hash`, plus `tokens` for later sign-ins).
- `POST /api/account/register {username, password}`: names the token's
  user. Username: 3-32 of `a-z 0-9 . _ -`; password ≥ 10 characters. The name
  is taken atomically (`<state>/by-name/<username>`, create_new).
- `POST /api/account/login`: verifies argon2id, adds a token, returns it. One
  error message for both unknown user and wrong password; a 300 ms delay.
- Admin names are **reserved**: registering one from the web is refused
  ("This username is reserved."), so nobody can claim it first. An admin
  account is made on the server: `NIXONTAB_PASSWORD=… nixontabd --state DIR
  --create-user <name>` (or the password on stdin), then served with
  `--admin <name>`.
- Server errors are sentences ("Wrong username or password."); the page
  shows them without the API route, translated when known (`tr_msg`, i18n.md).
- Admins (`--admin <username>`, `NIXONTAB_ADMINS`): `GET /api/admin/users`
  (no secrets), `POST /api/admin/impersonate {id}` → a **1 h token** to act as
  the user, logged in both access logs ("impersonated by admin X"). The page
  keeps the admin's token aside (`nixontab.admin.token`), loads the user's
  machine, shows a banner with "Return to my account". Secrets held by the
  user (mode "user") stay unreadable. `/api/session` returns `admin` and
  `impersonatedBy`; an impersonation token cannot use the admin API.
- `POST /api/account/logout`: removes this browser's token (the first
  browser's anonymous token stays valid).
- Page: `Vault.register/login/logout`; sign-in and sign-out save the running
  machine, store the new token (or drop it) and reload: the boot then opens
  that user's disk (`kwdata-<id>`) and session (`nixontab/<id>/`).
- Storage: `<state>/users/<id>/user.json` (0600), `<state>` 0700.

## Dependencies

- **Vault** (each user's key), **Persistence** / **Suspend and resume**
  (per-user disk and session), **User interface** (Réglages › Moi).

## Known problems

- No rate limiting beyond a fixed delay; no lockout.
- No password change or reset; a forgotten password loses the account.
- Signing out leaves a new anonymous user in the browser; the named user's
  disk stays in OPFS until erased.
- Token in localStorage (readable by any script of the origin).

## TODO

- Impersonation: warn the user (a notice at their next visit), or ask their
  consent first (an access request from admin X) — decided as a later TODO.
- SSO (OIDC), passkey sign-in, password change, sessions (devices) list/revoke;
  their UI goes in Réglages > Moi (ui-user.md).
- Rate limiting per IP and per username.

## Tests

### Covered

- `cargo test` `accounts_register_login_logout`: invalid names and short
  passwords refused, a taken name refused, wrong password refused, sign-in
  gives a working token, sign-out revokes it and keeps the first one.
- `users_and_tokens`: bad tokens refused (including path tricks).

### Covered (admin)

- `cargo test` `admins_impersonate_with_a_temporary_logged_token`.

### Not covered

- The admin page and the banner in the browser.
- The page's sign-in flow (reload onto the other user's disk) end to end.
- Concurrency (two registrations of the same name at once: create_new).
