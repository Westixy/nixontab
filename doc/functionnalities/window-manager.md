# Window manager

**Status:** partial (tiling and floating with gutters, edge resizing and snapping; the Bureau (titled "Wizard"), Code, Terminal, Monitor, Baloo and guest-port windows; every window closable, the Bureau reopened from the bar; the forest wallpaper; the palette; phones; one workspace)
**Code:** `ui/src/wm.ts`, `ui/src/wm.css`, `core/web/src/term.ts` (the Terminal), `ui/src/forest.ts` (the wallpaper), `ui/src/main.ts` (the windows), `ui/src/desk.ts` (`inWindowManager`)

## Index
<!-- index -->
- L23: TL;DR
- L37: Technical documentation
  - L39: The manager
  - L73: Moving and resizing
  - L89: The look
  - L100: The windows today
- L111: Dependencies
- L117: Known problems
- L125: TODO
- L133: Tests
  - L135: Covered
  - L157: Not covered

<!-- /index -->

## TL;DR

The page is a small desktop: a bar at the top (Mowgli, the workspaces, the
layout, the palette, the machine's state) and windows that **tile** (a main
window on the left, a stack on the right) or **float** (moved by their title,
resized by their corner, on top when focused). The **Bureau** (window id
`bureau`, titled **"Wizard"** since 2026-12-01) is the default, *home*
window: it can be closed like any other, and "Mowgli" in the bar (or the
empty desktop's button) reopens it as it was. The **code editor**, a
**Terminal**, the **Monitor** and **Baloo** (docked on the right) are windows
too, all on the same machine: opening, closing or moving a window reloads
nothing. On a phone, one window at a time and a bar to switch. The layout is
remembered (and follows the user: settings-sync.md).

## Technical documentation

### The manager

`WindowManager` (wm.ts) only owns the frames; each window is a `WindowSpec`:
`id`, `title`, `home` (the Bureau: the bar's "Mowgli" button, `.wm-brand`,
reopens it through `homeId()`; with no window open, `arrange()` shows
`.wm-empty`: "No window open. Ctrl K opens one." and an "Open · Wizard"
button), `closable` (`false` hides the close button; no window sets it any
more: the Bureau can be closed since 2026-12-01), `dock` (Baloo: beside the
tiling, not in it), `glass`, and `mount(body)`, called once, the first time
the window opens. Closing hides the frame and keeps the content mounted (the
code editor cannot be initialised twice); reopening shows it again.

- `register(spec, openNow)`: available in the palette; opened now, or if it
  was open last time. The focus goes to the window focused last time, else to
  what opens now, never to the dock.
- `open(id)` / `close(id)` / `focus(id)` / `setLayout('tile' | 'float')`.
- Tiling: the open windows in order, the first one main (56 % of the width),
  the others stacked. Floating: each window keeps its rectangle (cascade at
  first). A window can float alone (⧉ in its title bar, or dragged: a tiled
  window dragged starts floating), or be maximised (□).
- Each window's body is a CSS container (`container-type: inline-size`): the
  Bureau follows its window's width (icons-only navigation under 1100 px), not
  the screen's. A `ResizeObserver` on each body fires `resize` so the code
  editor lays itself out.
- The palette: the bar's button, or Ctrl+K (except when the code editor has the
  focus: its own shortcuts start with Ctrl+K). It lists the windows to open and
  the other layout; arrows and Enter.
- Saved in `localStorage` (`nixontab.wm`): the layout, the open windows, the
  focus, the floating rectangles; each save calls `settingsChanged()`, so the
  layout goes up to the user's settings on the server (`layout`,
  settings-sync.md) and comes back on another device.
- Phones (≤ 720 px): the focused window fills the area, a bottom bar lists the
  windows (Baloo included), the layout switch is hidden.

### Moving and resizing

- **Tiled**: gutters between the main window and the stack, and between
  stacked windows, share the space when dragged (`mainRatio`, per-window
  `weights`, remembered); a gutter before the dock sets Baloo's width. Tiled
  windows have no resize edges (the gutters do it).
- **Floating**: moved by the title, resized by **any edge or corner** (8 px
  zones, half outside the frame). A tiled window starts floating once its title
  is really dragged (a click only focuses it).
- **Snapping**: dragged to the left or right edge, a window takes that half;
  to the top, it is maximised; a preview shows where. A double click on the
  title maximises or restores (detected in the drag code: the drag would
  swallow `dblclick`).
- Changes the eye should follow (tile ⇄ float, snap, maximise) are animated
  (0.18 s); `prefers-reduced-motion` turns animations off.

### The look

A dark desktop inspired by unkernel's web demo (its principles, not its
files): a translucent, blurred bar; windows with a 1 px border, layered
shadows, a 34 px title bar that brightens when focused; glass windows
(`glass: true`, the Terminal) whose body lets the desktop show through. The
wallpaper (`forest.ts`) is drawn in SVG, no image files: conifers in the
distance, a leafy canopy in front, mist, the sun or the moon and stars; four
moments (dawn, day, dusk, night), starting with the hour's, fading to the
next every minute with a slow zoom (still with reduced motion).

### The windows today

| Window | Content | Notes |
|---|---|---|
| Bureau | `startDesk` (shell/src/desk.rs) | closable (hidden, not unmounted: it reopens as it was) from its title bar; reopened by "Mowgli" in the bar, Ctrl K, or the empty desktop's button; its own Baloo panel is off (`inWindowManager`); "Mode code" opens the Code window |
| Baloo | `AgentView` | docked; kept reachable (`window.nixontab.balooView`): wasm-bindgen frees a view JS drops |
| Terminal | `mountTerminal` (term.ts): xterm.js on a login shell (`vm.openPty`) | glass; WebGL rendering (DOM fallback); output batched per animation frame, raw bytes to xterm, back-pressure (reading pauses past 512 KiB unparsed, resumes under 64 KiB); keystrokes batched per microtask; fitted to the window (`stty size`); a shell that ends restarts on Enter |
| Monitor | `mountMonitor` (monitor.ts): resource-monitor.md | glass; pauses when closed or hidden |
| Code | `startWorkbench` (VS Code) | opened from the Bureau or the palette; `?ui=code` (or the last interface) opens it at start |
| `guest:<port>` | `mountGuestService` (portproxy.ts) | a web server in the VM through the port proxy (port-proxy.md); registered on demand by `window.nixontab.openGuestPort(port)` (main.ts) |

## Dependencies

- **User interface** (the Bureau), **Code interface** (the workbench),
  **Assistant** (Baloo's view), ux-overhaul.md (the design: workspaces per
  project, more windows).

## Known problems

- One workspace ("Perso"): workspaces per project come with the projects
  (module-architecture.md).
- The layout follows the user (`/api/settings`, settings-sync.md) but is one
  layout for every device (a phone and a laptop share it; last write wins).
- No keyboard shortcuts besides Ctrl+K (moving and switching windows by keyboard).

## TODO

- Workspaces per project, with their windows and their Baloo conversation.
- More windows: Courrier, a project, Réglages, a terminal, a guest service's page
  (the port proxy, [vm-runtime.md](vm-runtime.md#todo)).
- Keyboard: focus next/previous window, tile/float, close.
- The layout follows the user (done: `/api/settings`, ux-overhaul.md step C); per workspace when workspaces are projects.

## Tests

### Covered

- Chromium (scratchpad wm.mjs): the bar; the Bureau and Baloo at start (focus on
  the Bureau, no Baloo panel inside it); "Mode code" → Code tiled beside the
  Bureau, the editor sized to its window; floating and dragging a window; the
  palette (its items, "mosa" + Enter tiles again); the layout restored after a
  reload; a phone (one window, the bar, switching to Baloo). Baloo's view
  rendered (the form) after the GC fix.

- Chromium (wm2.mjs): the main and stack gutters and the dock gutter; a
  floating window resized by its left edge; snapping left (with its preview);
  a double click on a title maximises;
  the main ratio and Baloo's width remembered.
- Chromium (term.mjs): a Terminal from the palette (WebGL); `seq 1 200000` in
  1.9 s with the page smooth (95 % of frames ≤ 17 ms, the longest gap 67 ms);
  the shell sized to its window.

- `tests/wm-close.mjs` (Chromium, the VM, the real nixontabd, 5 checks):
  the Bureau open at start; closed from its title bar; the empty desktop says
  "No window open" and offers "Open · Wizard"; "Mowgli" in the bar reopens
  it, as it was (one `.desk`, not mounted again).

### Not covered

- Corners (the test's window was half off-screen); closing and reopening Code; many windows; the wallpaper's fades.
- The ad-hoc scripts (wm.mjs, wm2.mjs, term.mjs) are not in `tests/`.
