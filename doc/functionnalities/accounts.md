# Accounts

**Status:** partial (no SSO, no password reset, no rate limit)
**Code:** `server/src/secrets.rs` (`create_user`, `auth`, `register`, `login`, `logout`), `server/src/api.rs`, `ui/src/vault.ts`, `shell/src/desk.rs` (`view_me`: Réglages › Moi)

## Index
<!-- index -->
- L20: TL;DR
- L28: Technical documentation
- L72: Dependencies
- L77: Known problems
- L86: TODO
- L94: Tests
  - L96: Covered
  - L106: Covered (admin)
  - L112: Not covered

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
  server keeps sha256(secret): `token_hash` for an anonymous user's own token
  (it never expires: they have no password to come back with), `logins`
  (`{hash, expires}`) for sign-ins, which **expire after 60 days** (then: a new
  guest in that browser; signing in again brings the user back). Once named,
  the first browser's token moves to `logins` too: it expires and can be
  signed out. Old records (`tokens` without expiry, a named user's
  `token_hash`) are migrated when the server starts (`User::migrate`).
  At most 32 sign-ins per user (the oldest goes).
- `POST /api/account/register {username, password}`: names the token's
  user. Username: 3-32 of `a-z 0-9 . _ -`; password ≥ 10 characters. The name
  is taken atomically (`<state>/by-name/<username>`, create_new).
- `POST /api/account/login`: verifies argon2id, adds a token, returns it. One
  error message for both unknown user and wrong password; a 300 ms delay;
  10 tries per 10 minutes by address and by username (429, server.md).
- `POST /api/account/password {current, new}`: checks the current password
  (tries capped like sign-ins), sets the new one (≥ 10 characters), signs out
  every other browser (this one stays). Not with an impersonation token.
  Page: Réglages › Moi › "Change my password" (`view_password` in
  `shell/src/desk.rs`, `Vault.changePassword`).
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
- `POST /api/account/logout`: removes this browser's token (an anonymous
  user's own token stays valid: it is all they have).
- Page: `Vault.register/login/logout`; sign-in and sign-out save the running
  machine, store the new token (or drop it) and reload: the boot then opens
  that user's disk (`kwdata-<id>`) and session (`nixontab/<id>/`).
- Storage: `<state>/users/<id>/user.json` (0600), `<state>` 0700.

## Dependencies

- **Vault** (each user's key), **Persistence** / **Suspend and resume**
  (per-user disk and session), **User interface** (Réglages › Moi).

## Known problems

- No password reset; a forgotten password loses the account.
- An expired sign-in silently becomes a new guest in that browser (the
  page does not say "your session expired, sign in again").
- Signing out leaves a new anonymous user in the browser; the named user's
  disk stays in OPFS until erased.
- Token in localStorage (readable by any script of the origin).

## TODO

- Impersonation: warn the user (a notice at their next visit), or ask their
  consent first (an access request from admin X) — decided as a later TODO.
- SSO (OIDC), passkey sign-in, sessions (devices) list/revoke; their UI
  goes in Réglages > Moi (ui-user.md).
- Tell the user when a sign-in has expired, instead of a silent new guest.

## Tests

### Covered

- `cargo test` `accounts_register_login_logout`: invalid names and short
  passwords refused, a taken name refused, wrong password refused, sign-in
  gives a working token, sign-out revokes it and keeps the first one.
- `users_and_tokens`: bad tokens refused (including path tricks).
- `sign_ins_expire_and_a_new_password_signs_out_the_others`, `old_records_are_migrated`.
- `tests/server-hardening.mjs`: the sign-in cap, a password change over HTTP
  (wrong current refused, this browser kept, another signed out).

### Covered (admin)

- `cargo test` `admins_impersonate_with_a_temporary_logged_token`.
- `tests/network-grant.mjs`: the admin grants and revokes a user's network
  (Admin page: the Network column; `POST /api/admin/network`).

### Not covered

- The admin page and the banner in the browser.
- The page's sign-in flow (reload onto the other user's disk) end to end.
- Concurrency (two registrations of the same name at once: create_new).
