# User interface (Bureau)

**Status:** partial (home, modules, account and the assistant; the spaces are placeholders)
**Code:** `shell/src/desk.rs`, `ui/src/desk.ts`, `ui/src/desk.css`, `ui/src/main.ts`, `ui/public/modules/catalog.json`

## Index
<!-- index -->
- L22: TL;DR
- L29: Technical documentation
  - L31: Mounting
  - L48: Pages
  - L71: Look
- L77: Dependencies
- L82: Known problems
- L89: TODO
- L95: Tests
  - L97: Covered (ad-hoc Chromium)
  - L108: Not covered

<!-- /index -->

## TL;DR

The default interface for people, not developers: a sidebar (**Accueil**,
**Modules**, **Compte**, and a space per enabled module: Courrier, Compta,
Sites web), and **Baloo**, the assistant, in a panel on the right. In
French. "Mode code" switches to the workbench (ui-code.md).

## Technical documentation

### Mounting

`main.ts` reads the interface (boot menu, remembered in localStorage
`nixontab.ui`, default `user`) and calls `startDesk(container, shell, ctx)`
behind the splash. `DeskView` (Leptos) gets a bridge (desk.ts):

| Bridge | Does |
|---|---|
| `info()` | user (username, key mode), machine (settings, persistence, resumed), catalogue, module config, secret names, SSH public key |
| `saveModules(config)` | `PUT /api/modules` |
| `putSecret(name, value)` | the vault (encrypted to the user's key) |
| `register / login / logout` | accounts.md; sign-in and sign-out save the machine and reload |
| `githubStart / githubWait` | github.md (the code to type, then the outcome) |
| `profile()`, `saveProfile()`, `saveSession()` | personality and directives (module-protocol.md) |
| `setLanguage(lang)` | i18n.md: saves the session, reloads |
| `copy(text)`, `codeMode()`, `mountAssistant(el)` | clipboard; switch to the workbench in place (same VM, no reload; ui-code.md); the agent view in the panel |

### Pages

- **Assistant**: the personality (Baloo, Sobre, Mentor, Express) and the
  directives by scope: session (this tab), user (saved, `/api/profile`),
  orga (read-only, none yet). Saved, they are applied to the assistant and
  written to `~/.session-config/`.
- **Admin** (admins only): the users; "Configure" acts as one for an hour
  (accounts.md), with a banner and "Return to my account".
- **Accueil**: greeting, three cards (machine, modules ready/to complete,
  secrets and who holds the key), a "Pour bien démarrer" checklist (account,
  assistant key, a mailbox, GitHub), the spaces (open or enable).
- **Modules**: the catalogue as cards with a status chip (Prêt / À
  compléter / Désactivé); a module opens a detail panel: a switch, its fields
  (or its instances, with "Ajouter"), its secrets (set or not, never shown;
  "Garder" writes to the vault). "Enregistrer" saves the configuration.
- **Compte**: identity (create an account / sign in, or signed in + sign
  out), the vault (who holds the key; changing it is in the boot menu), the
  SSH public key (copy), GitHub (device flow, the code shown big).
- **Spaces**: what each will do, an example request for Baloo, a link to
  the module's settings.
- **Baloo**: `AgentView` re-themed through its `--vscode-*` variables;
  collapsible.

### Look

Light or dark with the system, system-ui font, cards with soft shadows, the
NixOS blues as accent; below 1100 px the sidebar keeps its icons and the
assistant folds.

## Dependencies

- **Accounts**, **Modules**, **Vault**, **SSH agent**, **GitHub**,
  **Assistant**, **Boot menu** (interface choice).

## Known problems

- The spaces (Courrier, Compta, Sites) are placeholders.
- The assistant (page agent) gets the vault's `llm/anthropic` when the
  Assistant module is on (a test setup; later a key per user/organisation).
- Changing who holds the key is only in the boot menu.

## TODO

- The spaces themselves (mail list, sites with preview and publish, doli).
- The assistant from the vault and with Baloo's persona.
- A secrets page (list, delete, access log); i18n.

## Tests

### Covered (ad-hoc Chromium)

- Home renders, the assistant panel mounts (agent view), no JS error.
- Modules: Courrier enabled, a mailbox filled in, its password saved to the
  vault ("enregistré"), saved; its chip turns "Prêt" and the Courrier space
  appears in the sidebar.
- Compte: create an account; the SSH public key is shown.
- Another browser context (dark mode): sign in → reload → "Bonjour, <name>"
  and the same module configuration.
- `tests/ui-smoke.mjs` runs the code interface (`?ui=code`).

### Not covered

- The assistant panel end to end; GitHub with a real client id; small
  screens; keyboard navigation; screen readers.
