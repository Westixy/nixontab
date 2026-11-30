// The v86 machine, shared by the browser and the snapshot builder: a snapshot
// only restores on the exact same machine (RAM size, devices), so both sides
// must build their options from here.

export const MEMORY_SIZE = 512 * 1024 * 1024;

/**
 * @param {(path: string) => string} at maps a site-relative path to a URL (browser) or a file path (Node)
 * @param {{ cmdline: string, initialState?: string, relayUrl: string }} opts
 *   relayUrl: the WISP endpoint (ws:// or wss://) for the VM's TCP connections.
 *   The network card is always present: a snapshot only restores on a
 *   machine with the same devices.
 */
export function machineOptions(at, { cmdline, initialState, relayUrl }) {
  const options = {
    wasm_path: at("vendor/v86/v86.wasm"),
    bios: { url: at("vendor/v86/bios/seabios.bin") },
    vga_bios: { url: at("vendor/v86/bios/vgabios.bin") },
    memory_size: MEMORY_SIZE,
    vga_memory_size: 2 * 1024 * 1024,
    filesystem: { baseurl: at("guest/flat/"), basefs: at("guest/fs.json") },
    virtio_console: { type: "none" }, // hvc0, owned by guestd
    net_device: { type: "virtio", relay_url: relayUrl }, // DHCP/DNS(DoH) in JS, TCP via WISP
    disable_speaker: true,
    autostart: true,
  };
  if (initialState) {
    // Restoring: the kernel is already in RAM, no need to download it.
    options.initial_state = { url: initialState };
  } else {
    options.bzimage = { url: at("guest/bzImage") };
    options.initrd = { url: at("guest/initrd") };
    options.cmdline = cmdline;
  }
  return options;
}
