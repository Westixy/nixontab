# Dolibarr

**Status:** planned (configuration and API key saved; no client yet)
**Type:** `accounting`
**Scope:** user (orga planned: a company's accounting)
**Code:** `ui/public/modules/mowgli/dolibarr/module.json` (legacy id `compta`)

## Index
<!-- index -->
- L22: TL;DR
- L30: Parameters
- L39: Technical documentation
- L46: Dependencies
- L51: Known problems
- L55: TODO
- L59: Tests
  - L61: Covered
  - L65: Not covered

<!-- /index -->

## TL;DR

The user's accounting in Dolibarr, driven from the machine by a client
**inspired by `doli`** (the user's own Gaston tooling) but written fresh,
generic: clients, time entries, invoices from time (Swiss QR-bill),
validation, PDF and mail draft, payments, unpaid invoices. Baloo uses it;
validating, sending and recording payments wait for the user's yes.

## Parameters

| Parameter | Kind | Required | Description |
|---|---|---|---|
| `url` | value | yes | The Dolibarr instance (`https://compta.example.ch`) |
| `user` | value | no | The API user |
| `apiKey` | module<`secret`> (`compta/dolibarr`) | yes | Dolibarr's API key, read by the client only |
| `mail` | module<`mail-account`> | no | Where invoice mails are drafted |

## Technical documentation

Planned: a CLI in the guest (Dolibarr REST API: thirdparties, projects/time,
invoices, payments) with JSON output for Baloo; `nixontab.secrets."compta/*" =
{ programs = [ that client ]; }`; the Swiss QR-bill checked before sending.
Not the `gaston-compta` repository (it holds a specific site's configuration).

## Dependencies

- Functionalities: **Guest secrets**, **Network (WISP)**.
- Modules: `secret`, optionally `mail-account`.

## Known problems

- None yet (not implemented).

## TODO

- The client and its commands; the Compta space (from ui-user.md).

## Tests

### Covered

- None (configuration only).

### Not covered

- Everything.
