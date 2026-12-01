# User interface (Bureau)

**Status:** partial (home, the onboarding, the Réglages page in four sections, admin, the Courrier space (reading); Sites and Compta are placeholders)
**Code:** `shell/src/desk.rs`, `shell/src/machine.rs`, `ui/src/desk.ts`, `ui/src/desk.css`, `ui/src/main.ts`, `ui/public/modules/` (module manifests)

## Index
<!-- index -->
- L22: TL;DR
- L36: Technical documentation
  - L38: Mounting
  - L77: Pages
  - L140: Look
- L152: Dependencies
- L158: Known problems
- L172: TODO
- L187: Tests
  - L189: Covered (ad-hoc Chromium, /tmp/claude-1000/nixontab-p2/settings.mjs, fresh.mjs)
  - L211: Not covered

<!-- /index -->

## TL;DR

The default interface for people, not developers (the window manager's
home window, titled "Wizard"): a sidebar (**Accueil**,
a space per enabled connection: Courrier, Compta, Sites web; then
**Réglages**, and **Admin** for admins), and **Baloo**, the assistant (his
own window in the window manager, window-manager.md). **Réglages** is the
one place for settings, in four sections: **Moi** (account, language, who
holds the key, the SSH key), **Machine** (size as presets, what is kept, the
interface at startup: they apply at the next start, or now with "Redémarrer
pour appliquer"), **Assistant** (personality, directives, model) and
**Connexions** (the modules: mail, accounting, sites, GitHub). "Mode code"
opens the workbench (ui-code.md).

## Technical documentation

### Mounting

`main.ts` mounts the Bureau as the window manager's default window and
calls `startDesk(body, shell, ctx)` behind the splash. `DeskView` (Leptos)
gets a bridge (desk.ts):

| Bridge | Does |
|---|---|
| `info()` | user (username, key mode), the running machine (settings, persistence, resumed), catalogue, module config, secret names, SSH public key, `key` (the vault's state), `next` (the machine's bounds on this device and the choice for the next start, from `preparedMachine()` in vm.ts) |
| `saveModules(config)` | `PUT /api/modules` |
| `putSecret(name, value)` | the vault (encrypted to the user's key) |
| `register / login / logout` | accounts.md; sign-in and sign-out save the machine and reload |
| `githubStart / githubWait` | github.md (the code to type, then the outcome) |
| `profile()`, `saveProfile()`, `saveSession()` | personality and directives (module-protocol.md) |
| `setLanguage(lang)` | i18n.md: saves the session, reloads |
| `saveMachine(choice)` | remembers `{cpus, memoryMiB, diskGiB, keep}` for the next starts (`rememberSettings`, as the boot menu's "Remember") |
| `restartMachine(choice)` | the same, then reloads straight into it: `nixontab.boot.pending` (sessionStorage, `PENDING_KEY`) carries the settings with `resume: false` (and `reset` to erase the changes), so the page boots without the who screen nor the menu; the disk is flushed first (no session saved: a boot follows) |
| `setStartInterface(ui)` | the interface at startup (`nixontab.ui`) |
| `keyAction(name, arg)` | the key: `newKey` (returns it, shown once), `toServer`, `keep` (passkey on this device), `unlock`, `unlockPasskey`; returns the key's new state |
| `copy(text)`, `codeMode()`, `mountAssistant(el)` | clipboard; open the Code window (same VM, no reload; ui-code.md); the agent view (none inside the window manager) |
| `adminUsers()`, `impersonate(id)`, `stopImpersonating()` | Admin (accounts.md): the users, act as one (reload into their machine), back |
| `mailList(account, page)`, `mailRead(account, id)` | the Courrier space: himalaya in the VM (courrier.md) |
| `finishOnboarding()` | `nixontab.onboarded = true`, sent to the server at once (onboarding.md) |
| `testConnection(command, values)` | "Test the connection": a manifest's `test.command`, `{param}` filled from the instance, run as `user` in the VM (30 s, the last 8 lines) |

`info()` also returns `onboarded` (true when `nixontab.onboarded` is set or
any module is already enabled) and the catalogue as format 2 manifests
(`catalog: cat.manifests`). Every `saveModules` / `putSecret` /
`saveProfile` calls `refreshSession` (desk.ts): `~/.session-config/` is
written again, the user's own secrets put in place (`applyCustomSecrets`,
guest-secrets.md), and the page's assistant re-initialised.

Opening the Bureau on Réglages from JS: `openSettings(section, module?)`
(desk.ts; `section` is `me`, `machine`, `assistant` or `connections`;
`module`, e.g. `mail`, opens Connexions at that module; false when no Bureau
is mounted), or at mount time `startDesk(el, shell, { ...ctx, startSettings:
{ section: 'machine' } })`. Both call `DeskView.showSettings(section,
module)`; `DeskView.showHome()` goes back to Accueil.

### Pages

- **Onboarding** (onboarding.md): a new user (never onboarded, no module
  on) lands on four steps instead of Accueil.
- **Accueil**: greeting, three cards (machine → Réglages › Machine,
  connections ready/to complete → Connexions, secrets and who holds the key
  → Moi), a "Pour bien démarrer" checklist whose steps open the right
  section (account → Moi, Baloo's key → Assistant, a mailbox → Connexions
  with Courrier open, GitHub → Connexions), the spaces (open, or enable:
  Connexions at that module).
- **Réglages**: laid out like a desktop settings app (`view_settings`): a
  source list on the left with **"Find a setting"** (filters the sections by
  name, hint and keywords in English and French; Enter opens the first
  match) and groups (Personnel: Moi; Système: Machine, Assistant;
  Intégrations: Connexions); on the right the account (avatar, name, who
  holds the key), the section's title and hint (Primer's Subhead), then its
  boxes. Settings are **rows**: what it is on the left, the control on the
  right (`.card.rows`, `.row`). Under 900 px the list goes on top. The
  sidebar's account button opens Moi.
  - **Moi**: *Compte* (create an account / sign in, or signed in + sign
    out, and *Mot de passe*: "Changer mon mot de passe" opens the form in
    place); *Langue* (Français / English, reloads); *Sécurité*: who holds the
    key, in plain words; "Garder ma clé moi-même" asks a confirmation, then
    shows the new key once (download, "Je l'ai gardée"); held by the user:
    "Confier ma clé au serveur", "Se souvenir sur cet appareil (passkey)";
    a locked key can be given here (text or passkey); the number of
    secrets; *Clé SSH* (the public key, copy).
  - **Machine**: *Taille*: Petite / Normale / Grande (shell/src/machine.rs:
    normal = the device's default, small = at most 2 CPUs and 1 GiB, large =
    all this device allows), "Avancé" shows the exact sliders (CPUs, memory,
    disk when kept); *Ce qui est gardé*: keep my changes / throwaway
    session (blocked with the reason when this browser cannot keep), "Effacer
    mes changements…" (a confirmation; erases at the next start only);
    *Au démarrage*: Bureau or code (saved at once). As soon as the choice
    differs from what is saved or from the running machine, a bar says it
    applies at the next start, with "Garder pour le prochain démarrage" and
    "Redémarrer pour appliquer".
  - **Assistant**: the personality (Baloo, Sobre, Mentor, Express), the
    directives by scope: session (this tab), user (saved, `/api/profile`),
    orga (read-only, none yet), applied to the assistant and written to
    `~/.session-config/`; *Modèle*: the assistant module's form (engine,
    model, the Anthropic key in the vault) with its own "Enregistrer".
  - **Connexions** (`view_connections`): the catalogue's modules (but the
    agents) in two groups, *Services* (`kind: provider`: mail, accounting,
    My secrets) and *Projects* (`kind: project`: a website), as cards with a
    status chip (Prêt / À compléter / Désactivé); a card opens a detail
    panel: a switch, its fields (shown by their `when`, checked as typed by
    `field_problem`), or its instances named by their `labelParam` (with
    "Ajouter"), its secrets (set or not, never shown, named by meaning;
    "Garder" writes to the vault); "Enregistrer" saves the configuration;
    "Test the connection" when the manifest has a `test.command`
    (`view_test`, the reason folded under "Details"). Then GitHub (device
    flow, the code shown big).
- **Admin** (admins only): the users; "Configure" acts as one for an hour
  (accounts.md), with a banner and "Return to my account".
- **Courrier** (`view_courrier`, courrier.md): the mailboxes' latest
  messages and reading one, through himalaya in the VM.
- **Other spaces** (Sites, Compta: `view_space`): what each will do, an
  example request for Baloo, a link to the connection's settings.
- **Baloo**: in the window manager, his own window (window-manager.md). Out
  of it, `AgentView` in a collapsible panel, or expanded (⤢), remembered
  (`nixontab.assist.wide`).

### Look

GitHub's look (Primer's tokens, light or dark with the system): white canvas,
1 px borders, 6 px radii, no shadows; Boxes with a grey header; green
primary buttons, grey bordered secondary ones; Labels (bordered pills) for
states, a Counter for numbers, ToggleSwitch, a segmented control; choices as
radio rows (a radio dot, the selected one blue); the selected list item
marked by a blue bar on its left. The system font stack, 14 px. The Bureau
follows its window's width (container queries): under 1100 px the sidebar
keeps its icons; under 900 px Réglages' list goes on top; under 760 px the
home cards stack; under 640 px the choices and the rows stack.

## Dependencies

- **Accounts**, **Modules**, **Vault**, **SSH agent**, **GitHub**,
  **Assistant**, **Boot menu** (the same machine settings, `rememberSettings`),
  **VM runtime** (`preparedMachine`, `PENDING_KEY`), **Window manager**.

## Known problems

- The Compta and Sites spaces are placeholders; Courrier only reads.
- The assistant (page agent) gets the vault's `llm/anthropic` when the
  Assistant module is on (a test setup; later a key per user/organisation).
- Machine settings follow the user (settings-sync.md) but are one set for
  every device: a phone gets the laptop's machine size (clamped to its
  bounds at start).
- The sliders' notes (bounds, free storage) come from vm.ts in English.
- "Redémarrer pour appliquer" ends the running programs (a boot, not a
  resume): said in the bar, not asked again.
- On a phone (window manager ≤ 720 px) the sidebar is stacked above the page
  (`.wm.phone .desk` in wm.css), taking a third of the screen.

## TODO

- Machine settings follow the user (done: `/api/settings`, ux-overhaul.md
  step C); per-device exceptions are a TODO there.
- Moi: passkeys and devices (sessions) list; change the password: the
  backend is in [accounts.md](accounts.md#todo), the UI goes in Moi.
- Connexions (**step A done 2026-12-01**, ux-overhaul.md): from the format 2
  manifests, services and projects grouped, `when`, names by meaning, "Test
  the connection" (himalaya). Left: tests for the other modules (Dolibarr's
  key has no guest consumer: a server-side test), providers split by type
  (module-marketplace.md).
- The spaces themselves: Courrier ([mail-account.md](../ai-modules/mail-account.md#todo)),
  Sites ([website.md](../ai-modules/website.md#todo)), Compta
  ([accounting-dolibarr.md](../ai-modules/accounting-dolibarr.md#todo)).

## Tests

### Covered (ad-hoc Chromium, /tmp/claude-1000/nixontab-p2/settings.mjs, fresh.mjs)

- Réglages: the four tabs; the sidebar Accueil / spaces / Réglages.
- Moi: create an account (toast, "Connecté en tant que"); sign out → who
  screen → guest → sign in again from Moi; English → reload → "Me / Machine /
  Assistant / Connections".
- Machine: presets on this device (2/1, 4/2, 12/4), Petite → the bar "Pas
  encore appliqué", "Garder pour le prochain démarrage" → remembered
  (`{cpus: 2, memoryMiB: 1024, …}`); the interface at startup saved; the
  erase confirmation; "Redémarrer pour appliquer" → reload without the who
  screen, the machine runs with 2 CPUs (`nproc` = 2), 1 GiB.
- Assistant: a user and a session directive added and listed; the model card.
- Connexions: Courrier enabled, a mailbox (id, address) and its password
  saved, configuration saved; the Courrier space appears in the sidebar.
- Home: the GitHub step opens Connexions, the machine card opens Machine.
- 1440×900 and 700×900 (phone mode), 1000×820; no page error.
- `tests/ui-smoke.mjs` runs the code interface (`?ui=code`).
- In `tests/` (Chromium, the VM, the real nixontabd): `ui-connections.mjs`
  (Connexions), `ui-onboarding.mjs`, `ui-courrier.mjs`, `settings-sync.mjs`,
  `custom-secrets-vm.mjs` (My secrets), `wm-close.mjs` (the Wizard closed
  and reopened).

### Not covered

- The key actions from Moi (held by me, passkey, back to the server, unlock)
  in a browser; "Effacer mes changements" through a restart; GitHub with a
  real client id; keyboard navigation of the tabs; screen readers.
