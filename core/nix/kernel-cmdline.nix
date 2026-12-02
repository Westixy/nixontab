# The kernel command line nixontab's images boot with (image.nix, the manifest).
# kw.root=initramfs keeps the root's own changes out of the data disk (persist.nix);
# psi=0: no pressure monitor threads, which would keep unkernel from parking
# the CPUs for a snapshot.
"console=hvc0 rdinit=/init kw.root=initramfs psi=0"
