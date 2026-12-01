{
  description = "nixontab: NixOS in a browser tab (unkernel)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    # Rig needs rustc >= 1.97.1; nixos-26.05 ships 1.95.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      inherit (nixpkgs) lib;
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; overlays = [ rust-overlay.overlays.default ]; };
      rustToolchain = pkgs.rust-bin.stable."1.97.1".default.override {
        targets = [ "wasm32-unknown-unknown" ];
      };

      # The guest's own flake, shipped to /etc/nixos (same layout as this repo,
      # nixpkgs pinned to the same revision).
      guestFlake = pkgs.runCommand "nixontab-etc-nixos" { } ''
        mkdir -p $out/nix
        cp ${./nix/guest.nix} $out/nix/guest.nix
        cp ${./nix/guest-etc.nix} $out/nix/guest-etc.nix
        cp ${./nix/persist.nix} $out/nix/persist.nix
        cp ${./nix/secrets.nix} $out/nix/secrets.nix
        cp ${./nix/ironclaw.nix} $out/nix/ironclaw.nix
        cp ${./nix/full.nix} $out/nix/full.nix
        cat > $out/flake.nix <<'EOF'
        {
          description = "nixontab guest: this machine's configuration";
          inputs.nixpkgs.url = "github:NixOS/nixpkgs/${nixpkgs.rev}";
          outputs = { nixpkgs, ... }: {
            nixosConfigurations.nixontab = nixpkgs.lib.nixosSystem {
              modules = [ ./nix/full.nix ];
            };
            # The lean machine (no module enabled): NixOS's essentials and Nix.
            nixosConfigurations.lean = nixpkgs.lib.nixosSystem {
              modules = [ ./nix/guest.nix ];
            };
          };
        }
        EOF
      '';

      # The full machine (modules enabled) and the lean one (none): lean-image.md.
      guest = nixpkgs.lib.nixosSystem {
        modules = [ ./nix/full.nix { nixontab.configSource = guestFlake; } ];
      };
      guestLean = nixpkgs.lib.nixosSystem {
        modules = [ ./nix/guest.nix { nixontab.configSource = guestFlake; } ];
      };
      toplevel = guest.config.system.build.toplevel;
      wasmCrate = pkgs.callPackage ./nix/wasm-crate.nix { inherit rustToolchain; };
    in
    {
      nixosConfigurations.guest = guest;
      nixosConfigurations.guest-lean = guestLean;

      packages.${system} = rec {
        inherit toplevel;
        unkernel = pkgs.callPackage ./nix/unkernel.nix { };
        # aarch64 derivations (the image's /bin/sh) build here through binfmt,
        # or come from the cache.
        image = pkgs.callPackage ./nix/image.nix { nixos = guest; };
        image-lean = pkgs.callPackage ./nix/image.nix { nixos = guestLean; };
        # Test fixture (tests/session.mjs): the next release of the image, one
        # more package, booted on a data disk the current one wrote.
        image-next = pkgs.callPackage ./nix/image.nix {
          nixos = guest.extendModules {
            modules = [ ({ pkgs, ... }: { environment.systemPackages = [ pkgs.jq ]; }) ];
          };
        };
        agent = wasmCrate { pname = "nixontab-agent"; src = ./agent; wasmName = "nixontab_agent"; };
        shell = wasmCrate { pname = "nixontab-shell"; src = ./shell; wasmName = "nixontab_shell"; };
        ui = pkgs.callPackage ./nix/ui.nix { };
        server = pkgs.callPackage ./nix/server.nix { };
        # Statically linked (rustls): copied to a host without Nix (deploy/redeploy.sh).
        server-static = pkgs.pkgsStatic.callPackage ./nix/server.nix { };
        site = pkgs.callPackage ./nix/site.nix { inherit unkernel image agent shell ui; imageLean = image-lean; };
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
