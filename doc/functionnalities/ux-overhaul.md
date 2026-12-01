# UI/UX overhaul (big TODO)

**Status:** partial (decided 2026-11-30; done 2026-12-01: proposals 1 and 2 (Réglages, the startup line), the window manager, steps A (Connexions from the manifests), B (Baloo on IronClaw), C (settings on the server), D (onboarding), E (Courrier, reading); left: F (visible states, design system, admin), the mock-up to validate)
**Code:** all of the interface: `shell/src/` (splash, desk, agent), `ui/src/` (main, desk, vault, sessionconfig, settings, wm), `ui/public/modules/` (manifests). The steps have their own pages: [settings-sync.md](settings-sync.md), [onboarding.md](onboarding.md), [courrier.md](courrier.md), [window-manager.md](window-manager.md), [ui-user.md](ui-user.md)

## Index
<!-- index -->
- L22: TL;DR
- L32: Technical documentation
  - L34: Decided: a window manager (2026-12-01)
  - L62: What hurts today
  - L82: Proposals
- L125: Dependencies
- L130: Known problems
- L134: TODO
- L208: Tests
  - L210: Covered
  - L218: Not covered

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

### Decided: a window manager (2026-12-01)

The Bureau becomes a **window manager**: what is the Bureau today (home,
navigation, settings) becomes the **default window**; Courrier, a project, the
code editor, a terminal, Baloo… open as other windows next to it. **Tiling and floating** (decided by the user); the rest decided here, to
revisit if needed:

- **Tiling by default**: windows share the screen automatically (a main
  window and a stack, like i3/dwm); any window can **float** (moved, resized,
  on top) or be maximised, and go back.
- **The Bureau is the default window** (home, navigation, settings);
  everything else opens from it. *Revised 2026-12-01*: it can be closed (it
  is titled "Wizard"), and "Mowgli" in the bar or the empty desktop reopens
  it (window-manager.md).
- **Workspaces = projects**: each project has its workspace (its page, its
  code editor, its terminals, its Baloo conversation); a personal workspace
  holds the Bureau and Courrier.
- **Baloo is a window too**, docked on the side by default; one conversation
  per workspace, so a project's Baloo knows that project.
- **Window kinds**: native views (Bureau, Courrier, a project, Settings), the
  code editor (the workbench), a terminal, later a guest service's web page
  (IronClaw's WebUI, through a port proxy).
- **Restored**: each workspace's layout is saved with the user's profile and
  comes back on the next visit, on any device.
- **Keyboard**: a command palette (Ctrl+K: open, switch, move a window) and a
  few shortcuts that do not fight the browser's.
- **Small screens**: one window at a time, a bar to switch between them.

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
- **The protocol is duplicated**: the catalogue (UI, `ui/public/modules/`), hard-coded TypeScript
  (himalaya's config, index lines), `nix/secrets.nix` (permissions), docs; the
  spec (module-protocol.md) is not what runs.
- **Baloo's panel** is narrow, its history is lost on reload, confirmations
  are prompt-level text.
- **States are unclear**: booting, saving, resumed, throwaway, offline, the
  VM stopped; errors are raw messages.

### Proposals

1. **One Settings area** (*implemented, 2026-12-01*: the Bureau's
   **Réglages**, ui-user.md; left: settings on the server, see TODO), sections:
   - *Me*: account, language, security (who holds the key, passkeys, sessions/devices);
   - *Machine*: size (CPU/memory/disk as presets: small / normal / large, details
     behind "advanced"), persistence (keep / throwaway / erase), default interface;
   - *Assistant*: personality, directives (user scope), model and key;
   - *Connections*: the modules and their secrets.
   User preferences live on the server (they follow the user); localStorage only
   caches; one versioned settings schema with migrations; URL parameters only
   for tests and links.
2. **Startup = who + go** (*implemented, 2026-12-01*: the line and
   "Changer", "Redémarrer à neuf"; boot-menu.md; the splash and the machine
   flow will be reworked again): the who screen (done) plus one line "Machine:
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

- **Proposals 1 and 2 (done 2026-12-01)**: Réglages in four sections (Moi,
  Machine, Assistant, Connexions) replaces the Assistant, Modules and Account
  pages; the sidebar is Accueil, the spaces, Réglages, Admin; Home's links
  open the right section; Machine's settings apply at the next start, or now
  with "Redémarrer pour appliquer"; the startup screen says "Machine : normale
  · gardée · Changer" and offers "Redémarrer à neuf". Left: the settings on
  the server (below); Moi's passkeys and devices (accounts.md); the knob notes
  in French; the boot menu itself still exists (behind "Changer") and keeps
  the key section; Connexions is still today's module forms (providers:
  phase 3).
- **Step A, Connexions from the manifests (done 2026-12-01)**: the Bureau
  reads the format 2 manifests (`ModuleDef` from `ManifestDef`, desk.rs):
  services (providers) and projects in two groups, agents in Assistant; a
  field or secret shown by its `when` (no more hard-coded `sites` case);
  values checked by type as the server does (email, email list, host:port,
  slug, URL); an instance named by its meaning (`instances.labelParam`: the
  mailbox's address) and its secret too, never the vault name; **"Test the
  connection"** runs the manifest's `test.command` in the VM on the saved
  settings (himalaya: `folder list`), the reason folded under "Details".
  Tested: `tests/ui-connections.mjs` (Chromium, the VM, 9 checks). The
  configuration is still keyed by legacy ids (`/api/modules`).
- **Step B, Baloo on IronClaw (done 2026-12-01, but the persona)**: with the
  assistant's engine set to IronClaw, Baloo's window is IronClaw's WebUI,
  started in the VM and opened through the port proxy, logged in
  (agent-ironclaw.md). Left: Baloo's persona in IronClaw's workspace, then
  IronClaw as the default engine and the page's agent retired.
- **Step C, settings on the server (done 2026-12-01)**: `GET|PUT
  /api/settings` (server/src/settings.rs: version 1, language, interface,
  machine — CPUs, memory, disk, kept —, the window layout; checked, an older
  version migrated); `ui/src/settings.ts` keeps localStorage as the cache the
  readers use, pulls at start (prepareVm, once the user is known; a first
  device with local settings sends them up; a language from another device
  reloads the page once into it), and sends the whole set up after any write
  (i18n.ts, desk.ts, vm.ts, wm.ts). Tested: `tests/settings-sync.mjs` (two
  devices of one user, 7 checks). Left: per-device exceptions (a phone may
  want a smaller machine than the laptop), conflict handling (last write
  wins).
- **Step D, the onboarding (done 2026-12-01)**: a new user (no module on,
  never onboarded) lands on four steps instead of Home, whatever page the
  Bureau was opened on: welcome and language; "What do you want to do?" (the
  services and projects of the catalogue, in plain words); connecting each
  chosen one (its form, a first instance already open, "Later" always
  possible, saved as it goes); meeting Baloo (the assistant's form: engine,
  model, key). Done once: `onboarded` in the user's settings (step C), so not
  again on another device. The page is not redrawn when the Bureau's info
  reloads (its steps are its own state). Tested: `tests/ui-onboarding.mjs`
  (9 checks). Left: Baloo greeting the user and proposing a first task (needs
  the persona in IronClaw); Home's checklist is still there for what was
  skipped.
- **Step E, the Courrier space (done 2026-12-01, reading)**: the Mail
  module's mailboxes (one tab each, by address), their latest messages
  (himalaya's JSON in the VM: `envelope list -p -s 25 -o json`; unread
  marked, "More" for the next page) and reading one (`message read`, then
  marked read, as any mail client); a mailbox that does not answer says so
  in plain words with a way to its settings; no mailbox: a way to add one.
  Tested: `tests/ui-courrier.mjs` against a real IMAP server (dovecot,
  started by the test; nixontabd with `--wisp-allow-private`), 5 checks.
  Left: drafts and replies (Baloo drafts, the user's yes sends), "ask Baloo
  about this message", attachments, folders, search.
- **Next step**: F. visible states, the design system, admin.
- **Step 1 (in progress, 2026-12-01)**: the information architecture as a
  clickable mock-up (a private Design artifact; its sources are kept out of git
  in `.ux-mockup/`): the map (where each setting goes), Startup (who + go),
  Home (what needs attention, Baloo with button confirmations), Settings (Me,
  Machine, Assistant, Connections), a connection ("Test the connection", what
  Baloo may do), the Courrier space. Revised after module-architecture.md:
  Connections = providers grouped by type (from the catalogue or a Nix
  derivation from the web, at the user's risk), Projects replace spaces (a
  project page: providers by role, AGENTS.md, the state option). To validate
  with the user.
- Then implement section by section.

## Tests

### Covered

- Proposals 1 and 2: ad-hoc Chromium (ui-user.md, boot-menu.md).
- Step A: `tests/ui-connections.mjs`; step B: `tests/ui-baloo.mjs`; step C:
  `tests/settings-sync.mjs`; step D: `tests/ui-onboarding.mjs`; step E:
  `tests/ui-courrier.mjs`; the window manager's close/reopen:
  `tests/wm-close.mjs` (all Chromium with the VM and the real nixontabd).

### Not covered

- Proposals 6–10 (not implemented); the mock-up (step 1) is not tested, it
  is to validate with the user; the QA agent (Sonnet, Chromium) tests each
  section as it lands, its runs are not in `tests/`.
