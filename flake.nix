{
  description = "nixontab: NixOS in a browser tab (v86)";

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
        cp ${./nix/guestd.nix} $out/nix/guestd.nix
        cp -r ${lib.cleanSourceWith { src = ./guestd; filter = p: t: baseNameOf p != "target"; }} $out/guestd
        cat > $out/flake.nix <<'EOF'
        {
          description = "nixontab guest: this machine's configuration";
          inputs.nixpkgs.url = "github:NixOS/nixpkgs/${nixpkgs.rev}";
          outputs = { nixpkgs, ... }: {
            nixosConfigurations.nixontab = nixpkgs.lib.nixosSystem {
              modules = [ ./nix/guest.nix ];
            };
          };
        }
        EOF
      '';

      guest = nixpkgs.lib.nixosSystem {
        modules = [ ./nix/guest.nix { nixontab.configSource = guestFlake; } ];
      };
      toplevel = guest.config.system.build.toplevel;
      wasmCrate = pkgs.callPackage ./nix/wasm-crate.nix { inherit rustToolchain; };
    in
    {
      nixosConfigurations.guest = guest;

      packages.${system} = rec {
        inherit toplevel;
        v86 = pkgs.callPackage ./nix/v86.nix { };
        rootfs = pkgs.callPackage ./nix/rootfs.nix { inherit v86 toplevel; };
        agent = wasmCrate { pname = "nixontab-agent"; src = ./agent; wasmName = "nixontab_agent"; };
        shell = wasmCrate { pname = "nixontab-shell"; src = ./shell; wasmName = "nixontab_shell"; };
        ui = pkgs.callPackage ./nix/ui.nix { };
        server = pkgs.callPackage ./nix/server.nix { };
        snapshot = pkgs.callPackage ./nix/snapshot.nix { inherit v86 rootfs; };
        site = pkgs.callPackage ./nix/site.nix { inherit v86 rootfs agent shell ui snapshot; };
        # Same site without the snapshot: quicker to rebuild while iterating.
        site-dev = pkgs.callPackage ./nix/site.nix { inherit v86 rootfs agent shell ui; };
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
        packages = [ pkgs.nodejs rustToolchain pkgs.binaryen ];
      };
    };
}
