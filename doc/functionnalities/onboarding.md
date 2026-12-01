# Onboarding

**Status:** partial (the four steps work and are remembered per user; Baloo does not greet the user nor propose a first task yet)
**Code:** `shell/src/desk.rs` (`view_onboarding` L801, `save_now` L781, the trigger in `Desk::reload` L474), `ui/src/desk.ts` (`info().onboarded`, `finishOnboarding`), `ui/src/settings.ts` (`onboarded`), `server/src/settings.rs` (`onboarded`), `ui/src/desk.css` (`.onboarding`, `.onb-*`)

## Index
<!-- index -->
- L22: TL;DR
- L30: Technical documentation
  - L32: When it shows
  - L46: The four steps
  - L66: Done once
- L72: Dependencies
- L78: Known problems
- L86: TODO
- L91: Tests
  - L93: Covered
  - L101: Not covered

<!-- /index -->

## TL;DR

A new user lands on four steps instead of Accueil: welcome and language;
"What do you want to do?" (the catalogue's services and projects in plain
words); connecting each chosen one; meeting Baloo (the assistant's form).
"Later" / "Skip" is always possible, each step saves as it goes, and it is
done once per user (their settings on the server). (ux-overhaul.md, step D.)

## Technical documentation

### When it shows

`Desk::reload` (desk.rs) loads `info()`; on the **first** load, if
`info.onboarded` is false, the page is set to `Page::Onboarding`, whatever
page the Bureau was asked to open on (a lean machine opens Réglages ›
Connexions otherwise). `info().onboarded` (desk.ts) is true when
`nixontab.onboarded` is `"true"` in localStorage (the settings cache, pulled
from the server at start: settings-sync.md) **or** any module is already
enabled (a user who had set things up before the onboarding existed).

The page is not redrawn when the Bureau's info reloads (a save): the main
view tracks `d.info` for every page but the onboarding, whose steps are its
own state (signals `step`, `chosen`, `at`).

### The four steps

1. **Welcome** — a lead sentence and the language (Français / English:
   `setLanguage`, which saves and reloads the page). "Skip, I will look
   around" finishes at once.
2. **What do you want to do?** — one card per catalogue module whose `kind`
   is not `agent` (name, summary, icon), multi-select. "Continue" enables each
   chosen module; a module with `instances` (a mailbox, a site, a secret)
   gets one instance pre-filled with its params' defaults, so its form opens
   ready; the configuration is saved now (`save_now` → `saveModules`).
   Nothing chosen ("Nothing for now"): straight to step 4.
3. **Connect {module} (i/n)** — the chosen modules one by one, each with the
   same form as Réglages › Connexions (`view_module`); "Save and continue"
   saves if something changed; "Later" moves on.
4. **Meet Baloo** — the agent module (`kind: agent`, `mowgli/assistant`) is
   enabled and its form shown (engine, model, the key in the vault);
   "Finish" saves if needed then finishes; "Later" finishes.

Finishing (`finish`): `finishOnboarding()` then Accueil.

### Done once

`finishOnboarding` (desk.ts) sets `nixontab.onboarded = true` and calls
`settingsChanged(0)`: the flag goes to the user's settings on the server at
once, so another device does not show the onboarding again.

## Dependencies

- **User interface** (the Bureau, `view_module`), **Modules** (the catalogue's
  `kind`, `instances`, defaults), **Settings on the server** (`onboarded`),
  **i18n** (the language step), **Assistant** (the last step's form).

## Known problems

- Baloo does not introduce himself nor propose a first task (needs Baloo's
  persona in IronClaw: agent-ironclaw.md).
- Accueil's "Pour bien démarrer" checklist is still there for what was
  skipped (two ways to the same thing).
- Changing the language reloads the page: the onboarding restarts at step 1.

## TODO

- Baloo's greeting and a first task, then retire Accueil's checklist.
- A way to run the onboarding again (from Réglages).

## Tests

### Covered

- `tests/ui-onboarding.mjs` (Chromium, the VM, the real nixontabd, 9
  checks): a new user lands on "Welcome"; step 2; picks Mail → "Connect
  Mail"; Mail is on, saved on the server; "Later" → "Meet Baloo" with the
  assistant's form; "Finish" → Accueil; `onboarded: true` in the user's
  settings on the server; after a reload it does not come back.

### Not covered

- The language step (the reload), several modules chosen, "Skip" at step 1,
  "Nothing for now", a module saved with values at step 3.
