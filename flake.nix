{
  description = "Mowgli: a workspace where the user lives among their agents, on nixontab (NixOS in a browser tab)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    # nixontab: Linux on pure WebAssembly (the VM, the bare guest, the WISP
    # relay). In this repository for now (core/); its own repository later.
    nixontab = {
      url = "path:./core";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Rig needs rustc >= 1.97.1; nixos-26.05 ships 1.95.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, nixontab, rust-overlay }:
    let
      inherit (nixpkgs) lib;
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
      rustToolchain = pkgs.rust-bin.stable."1.97.1".default.override {
        targets = [ "wasm32-unknown-unknown" ];
      };

      # Parts of the nixontab input by their content only (builtins.path): its
      # path is a subdirectory of this whole repository, so naming it would make
      # every change anywhere a new image (and a new upload at deploy).
      fromNixontab = sub: builtins.path { path = "${nixontab}/${sub}"; name = "nixontab-" + builtins.replaceStrings [ "/" ] [ "-" ] sub; };

      # The guest's own flake, shipped to /etc/nixos: nixontab's guest in
      # nix/nixontab/, Mowgli's modules in nix/ (nixpkgs pinned to the same revision).
      guestFlake = pkgs.runCommand "nixontab-etc-nixos" { } ''
        mkdir -p $out/nix/nixontab
        cp ${fromNixontab "nix"}/{guest.nix,guest-etc.nix,persist.nix,prompt.nix,prompt.bash} $out/nix/nixontab/
        cp ${./nix/mowgli.nix} $out/nix/mowgli.nix
        cp ${./nix/motd.bash} $out/nix/motd.bash
        cp ${./nix/secrets.nix} $out/nix/secrets.nix
        cp ${./nix/ironclaw.nix} $out/nix/ironclaw.nix
        cp ${./nix/full.nix} $out/nix/full.nix
        cat > $out/flake.nix <<'EOF'
        {
          description = "Mowgli guest: this machine's configuration";
          inputs.nixpkgs.url = "github:NixOS/nixpkgs/${nixpkgs.rev}";
          outputs = { nixpkgs, ... }: {
            nixosConfigurations.nixontab = nixpkgs.lib.nixosSystem {
              modules = [ ./nix/nixontab/guest.nix ./nix/full.nix ];
            };
            # The lean machine (no module enabled): NixOS's essentials and Nix.
            nixosConfigurations.lean = nixpkgs.lib.nixosSystem {
              modules = [ ./nix/nixontab/guest.nix ./nix/mowgli.nix ];
            };
          };
        }
        EOF
      '';

      # The full machine (modules enabled) and the lean one (none): lean-image.md.
      # Both are nixontab's bare guest plus Mowgli's modules.
      guest = nixpkgs.lib.nixosSystem {
        modules = [ nixontab.nixosModules.guest ./nix/full.nix { nixontab.configSource = guestFlake; } ];
      };
      guestLean = nixpkgs.lib.nixosSystem {
        modules = [ nixontab.nixosModules.guest ./nix/mowgli.nix { nixontab.configSource = guestFlake; } ];
      };
      toplevel = guest.config.system.build.toplevel;
      wasmCrate = pkgs.callPackage ./nix/wasm-crate.nix { inherit rustToolchain; };
      mkImage = nixontab.lib.mkImage pkgs;
    in
    {
      nixosConfigurations.guest = guest;
      nixosConfigurations.guest-lean = guestLean;

      packages.${system} = rec {
        inherit toplevel;
        inherit (nixontab.packages.${system}) unkernel;
        # aarch64 derivations (the image's /bin/sh) build here through binfmt,
        # or come from the cache.
        image = mkImage guest;
        image-lean = mkImage guestLean;
        # Test fixture (tests/session.mjs): the next release of the image, one
        # more package, booted on a data disk the current one wrote.
        image-next = mkImage (guest.extendModules {
          modules = [ ({ pkgs, ... }: { environment.systemPackages = [ pkgs.jq ]; }) ];
        });
        agent = wasmCrate { pname = "nixontab-agent"; src = ./agent; wasmName = "nixontab_agent"; };
        shell = wasmCrate { pname = "nixontab-shell"; src = ./shell; wasmName = "nixontab_shell"; };
        ui = pkgs.callPackage ./nix/ui.nix { web = fromNixontab "web/src"; };
        server = pkgs.callPackage ./nix/server.nix { relay = fromNixontab "relay"; };
        # Statically linked (rustls): copied to a host without Nix (deploy/redeploy.sh).
        server-static = pkgs.pkgsStatic.callPackage ./nix/server.nix { relay = fromNixontab "relay"; };
        site = pkgs.callPackage ./nix/site.nix {
          inherit unkernel image agent shell ui;
          imageLean = image-lean;
          inherit (nixontab.lib) manifest;
        };
        default = site;
      };

      apps.${system}.default = {
        type = "app";
        # NIXONTAB_RELAY_HOSTS=api.example.com nix run .   (LLM endpoints without CORS)
        program = toString (pkgs.writeShellScript "nixontab" ''
          exec ${self.packages.${system}.server}/bin/nixontabd \
            --site ${self.packages.${system}.site} --listen 127.0.0.1:''${PORT:-8080} "$@"
        '');
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = [ pkgs.nodejs pkgs.bun rustToolchain pkgs.binaryen ];
      };
    };
}
