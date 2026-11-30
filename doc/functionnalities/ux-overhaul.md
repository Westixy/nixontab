# UI/UX overhaul (big TODO)

**Status:** planned (decided 2026-11-30: the PoC works; making it usable is the next big piece)
**Code:** all of the interface: `shell/src/` (splash, desk, agent), `ui/src/` (main, desk, vault, sessionconfig), `ui/public/modules/catalog.json`

## Index
<!-- index -->
- L21: TL;DR
- L31: Technical documentation
  - L33: What hurts today
  - L53: Proposals
- L93: Dependencies
- L98: Known problems
- L102: TODO
- L107: Tests
  - L109: Covered
  - L113: Not covered

<!-- /index -->

## TL;DR

nixontab is a good proof of concept, but not usable as a product yet. A full
pass on the interface, the configuration and everyday use: settings redefined
and consolidated in one place, the boot menu and the Bureau's menus
rationalised, the module protocol unified (one manifest drives everything),
real spaces instead of placeholders, and a consistent visual design. This page
lists the problems seen in the PoC and the proposals; each proposal becomes a
functionality page when it is designed.

## Technical documentation

### What hurts today

- **Settings are scattered**: the boot menu (CPUs, memory, disk, keep, erase,
  key, interface), the Bureau's Account (language, key, SSH, GitHub),
  Modules, the Assistant page, localStorage keys (`nixontab.*`), URL
  parameters (`?boot`, `?ui`). The same thing (the key, the interface) is set
  in two places; preferences stay in one browser.
- **The boot menu is a developer's tool** (GRUB-like knobs) shown to every user.
- **Modules are forms without feedback**: "Ready" means "fields filled", not
  "it connects"; secrets are raw names (`mail/sotil`).
- **The spaces are placeholders** (Courrier, Sites, Compta): the user goes
  through Baloo or the terminal for everything.
- **The protocol is duplicated**: `catalog.json` (UI), hard-coded TypeScript
  (himalaya's config, index lines), `nix/secrets.nix` (permissions), docs; the
  spec (module-protocol.md) is not what runs.
- **Baloo's panel** is narrow, its history is lost on reload, confirmations
  are prompt-level text.
- **States are unclear**: booting, saving, resumed, throwaway, offline, the
  VM stopped; errors are raw messages.

### Proposals

1. **One Settings area**, sections:
   - *Me*: account, language, security (who holds the key, passkeys, sessions/devices);
   - *Machine*: size (CPU/memory/disk as presets: small / normal / large, details
     behind "advanced"), persistence (keep / throwaway / erase), default interface;
   - *Assistant*: personality, directives (user scope), model and key;
   - *Connections*: the modules and their secrets.
   User preferences live on the server (they follow the user); localStorage only
   caches; one versioned settings schema with migrations; URL parameters only
   for tests and links.
2. **Startup = who + go**: the who screen (done) plus one line "Machine:
   normal, kept · change"; the GRUB-like menu becomes the *Machine* settings
   (and a recovery entry: fresh boot, erase).
3. **Onboarding** for a new user: language → what do you want to do (mail,
   sites, accounting…) → connect those (module wizard) → Baloo introduces
   himself and proposes a first task. Replaces the Home checklist.
4. **Modules from manifests** (module-protocol.md): one `module.json` per
   module drives the form (typed fields, validation), the NixOS module (per-user
   image), the files, the index and directives, the permissions. Each module
   gets a **"Test the connection"** action and a real status (connected /
   failing: why). Secrets are shown by their meaning ("password of
   alice@example.com"), with replace/remove.
5. **Real spaces**: Courrier first (inbox list, read, drafts, "ask Baloo about
   this mail"), on himalaya's JSON; then Sites, Compta.
6. **Baloo everywhere, the same**: one conversation shared by the Bureau and
   the code interface, side panel or expanded, history kept per user,
   tool calls folded, **confirmations as buttons** (a technical gate for
   external effects, not only the prompt).
7. **Visible states**: a machine indicator (starting / ready / saving /
   throwaway / stopped) with plain-language explanations; errors that say what
   to do.
8. **Design system**: tokens and components shared by the splash, the Bureau
   and Baloo; responsive (tablet, phone: read and talk to Baloo); keyboard and
   contrast; a check for missing translations.
9. **Admin**: users (search, roles), the access log, impersonation with consent.
10. **Rationalise the protocol and the menus**: one name per concept
    (Bureau/Desk, Modules/Connections, Account/Me), fewer entries, each setting
    in exactly one place; deprecate what the redesign replaces.

## Dependencies

- Everything in the interface: boot-menu, ui-user, ui-code, accounts, vault,
  modules, module-protocol, assistant, i18n.

## Known problems

- See "What hurts today".

## TODO

- Agree on the information architecture (screens and navigation) with the user,
  then a clickable mock-up, then implement section by section.

## Tests

### Covered

- None (planned).

### Not covered

- Everything; the QA agent (Sonnet, Chromium) will test each section as it lands.
