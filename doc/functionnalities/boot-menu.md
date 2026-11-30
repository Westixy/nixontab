# Boot menu

**Status:** working
**Code:** `shell/src/splash.rs`, `ui/src/splash.css`, `ui/src/main.ts`, `ui/src/vm.ts` (`prepareVm`, `rememberSettings`)

## Index
<!-- index -->
- L23: TL;DR
- L42: Technical documentation
  - L44: Splash.configure(opts, actions)
  - L56: Behaviour
  - L72: The splash
- L79: Dependencies
- L84: Known problems
- L88: TODO
- L92: Tests
  - L94: Covered (ad-hoc Chromium scripts, not in tests/ yet)
  - L102: Covered (who)
  - L109: Not covered

<!-- /index -->

## TL;DR

**First, who is there** (`Splash.who()`): "Continue as <name>" (Enter), another
account (sign in, or create the account: names this guest), a guest, or the
machine settings. Meanwhile the known user's machine **starts behind the
screen** (their saved session, else a boot, as the menu's default entry), so
continuing is almost instant. Another account, a new guest, or other settings:
the page reloads into that choice (`nixontab.boot.pending` in sessionStorage:
no second question, no speculative boot); the machine started behind is
terminated, not saved. No speculative boot when the key must be given first
(locked vault) or with `?boot=menu`. `?boot=now` skips it all (tests).

Before the boot, a boot-loader-like menu (Leptos): the entries (**Resume my
session** / **Fresh boot**, ↑/↓), a 3 s countdown, Enter boots, any other key
opens the settings: **Interface** (user / code), **Machine** (CPUs, memory),
**Disk** (keep or throwaway, size, erase), **Key** (who holds the age key,
passkey). Then the splash shows the boot (or resume) steps over the console
log.

## Technical documentation

### Splash.configure(opts, actions)

`opts` (JSON, `BootOptions` in splash.rs): the knobs (`cpus`, `memoryMiB`,
`diskGiB`: min/max/step/value/default/note, computed by `prepareVm` for this
device), `keep`, `keepBlocked`, `resume` (the saved session's line, or none),
`vault` (the key's state: mode, locked, kept, passkeys, resumable), `ui`,
`label`, `seconds` (0: settings open at once). `actions`: async functions the
Key section calls (`unlock`, `unlockFile`, `unlockPasskey`, `newKey`,
`toServer`, `keep`), each returning the key's new state.

Resolves with `{ cpus, memoryMiB, diskGiB, keep, reset, resume, ui, remember }`.

### Behaviour

- Countdown 3 s; paused by the arrows, or when a saved session waits for a
  locked key (it does not boot over it).
- Keys: Enter boots the chosen entry; ↑/↓ choose; any other key opens the
  settings (not while typing in a field).
- Resume needs the key unlocked and the session saved with the current key.
- Bounds: CPUs up to `hardwareConcurrency` (1 without cross-origin isolation);
  memory 512 MiB to half of `deviceMemory`, 4 GiB at most (wasm32); disk from
  its current size (it only grows) to the browser's free storage, 64 GiB at
  most.
- Remembered (localStorage, "Remember"): CPUs, memory, disk size, keep. The
  interface is always remembered. Reset and resume are for one boot.
- `?boot=now`: no menu, the default entry; `?boot=menu`: settings at once;
  `?ui=code|user`: the interface for this load.

### The splash

Steps advance from `step(id)` (JS) and from console markers ("Linux
version", "erofs (device wda): mounted", "Welcome to NixOS"…); a resume
shows its own steps (`resuming()`). Stalled after 90 s: the log comes into
focus. The boot clock starts after the menu.

## Dependencies

- **VM runtime** (`prepareVm`), **Vault** (Key section), **Suspend and
  resume** (the resume entry), **Persistence** (disk).

## Known problems

- The menu's strings are English while the Bureau is French.

## TODO

- Move the ad-hoc Chromium scenarios (menu, disk, key) into `tests/`.

## Tests

### Covered (ad-hoc Chromium scripts, not in tests/ yet)

- Countdown, any key opens the settings, the countdown stops, chosen values
  reach the guest (`nproc`, `free`), remembered after a reload.
- Disk: keep 10 GiB, throwaway, back to keep, erase.
- Key: held by me, passkey (virtual authenticator with PRF), pasted key,
  wrong key, back to the server; the countdown waits for a locked key.

### Covered (who)

- Chromium (scratchpad who.mjs): a new visitor (form open, the machine booting
  behind, guest → Bureau in 1.4 s); a known user ("Continue as", Enter after
  the resume behind → Bureau in 1.4 s); unchanged settings: no reload; sign
  in as another account → straight into their machine; wrong password shown.

### Not covered

- The who screen with a locked key (user-held, not kept); changed settings
  after a speculative boot (the reload path).

- The interface choice (user / code) through the menu (`?ui=` is used by tests).
- Keyboard-only navigation of the settings.
