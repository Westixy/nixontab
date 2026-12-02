# An image's manifest (guest/manifest*.json), as vm.ts reads it: shell text
# for a builder (the size is read when it runs).
{ unkernel, image, distro }:
''
  {
    "image": "${image.imageId}",
    "toplevel": "${image.toplevel}",
    "cmdline": "${image.cmdline}",
    "size": $(stat -Lc %s ${image}),
    "unkernel": "${unkernel.version}",
    "distro": "${distro}"
  }''
