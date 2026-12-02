# Baloo's window

**Status:** working (IronClaw's WebUI or Claude Code's terminal, in a Mowgli frame; the page's old agent is gone from it)
**Code:** `ui/src/baloo.ts`, `ui/src/baloo.css`, `ui/src/ironclaw.ts` (`startIronClaw`, `stopIronClaw`), `core/web/src/term.ts` (`mountTerminal` options), `ui/src/vm.ts` (`openPty` with a command), `ui/src/main.ts` (the `baloo` window), `ui/src/vault.ts` (`modules`: the legacy engine), `ui/public/modules/mowgli/assistant/module.json` (`engine`)

## Index
<!-- index -->
- L22: TL;DR
- L32: Technical documentation
  - L34: The frame (`mountBaloo`)
  - L60: IronClaw
  - L69: Claude Code
- L83: Dependencies
- L91: Known problems
- L101: TODO
- L108: Tests
  - L110: Covered
  - L119: Not covered

<!-- /index -->

## TL;DR

Baloo is not drawn by Mowgli any more: it is a real tool running in the
user's machine, shown with its own interface. **IronClaw** (the default):
its WebUI (chat, memory, routines, approvals) through the port proxy.
**Claude Code**: its terminal interface (`claude`) in xterm. Mowgli draws the
frame around it: who (Baloo), the engine (a switch), the state, Restart,
Open in a new tab; and it checks what the tool needs before starting (the
full image, the LLM key), saying what to do when something is missing.

## Technical documentation

### The frame (`mountBaloo`)

- **Bar**: Baloo's avatar and name ("your assistant"); a segmented control
  IronClaw | Claude Code (a hint on each); the state as a Label (Checking,
  Starting with a blinking dot, Ready, Stopped, Problem); Restart (↻); Open
  in a new tab (↗, IronClaw only: its proxied origin).
- **Stage**: the tool, or a panel: waiting (spinner, a clock in seconds for
  IronClaw: its first start takes up to a minute), a need (what is missing
  and a button to fix it), a failure (the message, "Try again", and the last
  20 lines of `~/.cache/ironclaw-serve.log` under "Details").
- **Checks, in order**: the machine has booted ("Your machine is
  starting…"); the tool is installed (`command -v ironclaw` / `claude`:
  only in the full image, which a user gets once any module is on, the
  assistant included; else "Baloo is not in this machine yet" → Réglages ›
  Assistant); the vault has `llm/anthropic` (else "Baloo needs your Anthropic
  key" → Réglages › Assistant). The key never enters the VM: both tools call
  `llm.internal` with a placeholder, the server adds it (llm-endpoint.md).
- **Engine**: `assistant.values.engine`, `ironclaw` (default) or
  `claude-code`. The switch applies at once (no restart of the machine) and
  is saved with the assistant module (`PUT /api/modules`). An older value
  (`claude`, the page's Rig agent) reads as IronClaw (`engineOf`, and
  `Vault.modules` rewrites it so a save passes the server's check).
- Each mount has a number: a late result of an earlier one (a switch while
  IronClaw is starting) is dropped.
- Look: Primer's tokens (as desk.css), light or dark with the system.

### IronClaw

`startIronClaw` (agent-ironclaw.md): `ironclaw serve` on 127.0.0.1:3000 in
the VM if nothing answers there, its login token, `/login?token=…` through
the port proxy in a sandboxed frame on its own origin
(`allow-scripts allow-same-origin allow-forms allow-popups allow-downloads
allow-modals`, `referrerpolicy=no-referrer`). Restart: `stopIronClaw`
(`pkill -f 'ironclaw [s]erve'`, waits until the port is free), then start.

### Claude Code

A pty running `bash -lc` (`openPty({ command })`): it writes
`~/.claude/CLAUDE.md` — Baloo for Claude Code, importing
`~/.session-config/` (protocol, personality, house rules, agent
instructions) and pointing at the user and session directives — **only if
the file is absent or still ours** (first line `<!-- Mowgli:`; a user's own
is never touched), then `cd ~ && exec claude`. Claude Code's first-run
answers (theme, the placeholder key, the home trusted) are set at boot
(`nix/full.nix`, `nixontab-claude-defaults`). xterm with GitHub's dark
terminal colours (its TUI is drawn for a dark theme), WebGL when available,
the same back-pressure as the Terminal window. When it exits: "Claude Code
stopped · Enter or Restart". Restart kills the pty and starts it again.

## Dependencies

- **Port proxy** (IronClaw's origin), **LLM endpoint** (the key added by
  the server), **Lean and full images** (the tools), **Window manager** (the
  docked `baloo` window), **Vault** (`llm/anthropic`), **Modules** (the
  assistant's `engine`), **Session config** (Baloo's character for Claude
  Code).

## Known problems

- IronClaw does not get Baloo's character yet (its identity files live in
  its database; agent-ironclaw.md): in IronClaw, Baloo is IronClaw's own
  agent with the house rules only as far as the user tells it.
- The key check reads the vault's names: a key under another name (an
  OpenAI-compatible endpoint) is not recognised.
- Claude Code's terminal is always dark, the frame follows the system.
- The code interface still has the page's Rig agent in its sidebar.

## TODO

- Baloo's character and the directives into IronClaw's workspace.
- Approvals of sensitive actions in the frame (a send, a push) once the
  tools' hooks report them (module-protocol.md).
- Remove the Rig agent from the code interface too, then from the code.

## Tests

### Covered

- `tests/ui-baloo.mjs` (Chromium, the VM, nixontabd): the frame (name,
  engines, IronClaw by default, no old agent); IronClaw framed through the
  proxy, logged in, the state Ready and "open in a new tab"; the proxy's
  frame headers; the switch to Claude Code (its process runs as the user,
  `~/.claude/CLAUDE.md` written, the engine saved); without the key, the
  panel and its button.

### Not covered

- A real conversation (needs a real key): IronClaw's and Claude Code's turns
  through `llm.internal` are covered by agent-ironclaw.md's ad-hoc runs.
- The lean image's panel (no tool installed).
- Restart of IronClaw.
