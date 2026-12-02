{
  description = "nixontab: Linux (NixOS) in a browser tab, on pure WebAssembly (unkernel)";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      guest = nixpkgs.lib.nixosSystem { modules = [ self.nixosModules.guest ]; };
    in
    {
      # The bare guest: NixOS run by unkernel (aarch64, booted as a container),
      # its host services (kwtty, the console), persistence, the user. A
      # distribution adds its own modules on top.
      nixosModules.guest = ./nix/guest.nix;
      nixosConfigurations.guest = guest;
      # The nested demo's server (nix/server-guest.nix): the bare guest serving the site.
      nixosConfigurations.server = nixpkgs.lib.nixosSystem {
        specialArgs = {
          relay = self.packages.${system}.relay-aarch64;
          siteShell = self.packages.${system}.site-shell;
          unkernelVersion = self.packages.${system}.unkernel.version;
        };
        modules = [ self.nixosModules.guest ./nix/server-guest.nix ];
      };

      lib = {
        # An unkernel distro image (erofs) of a NixOS system built with nixosModules.guest.
        mkImage = pkgs: nixos: pkgs.callPackage ./nix/image.nix { inherit nixos; };
        # Its manifest (shell text with a heredoc's substitutions: see nix/site.nix).
        manifest = import ./nix/manifest.nix;
      };

      packages.${system} = rec {
        unkernel = pkgs.callPackage ./nix/unkernel.nix { };
        image = self.lib.mkImage pkgs guest;
        relay = pkgs.callPackage ./nix/relay.nix { };
        # Static (musl): for a host without Nix (deploy/redeploy.sh).
        relay-static = pkgs.pkgsStatic.callPackage ./nix/relay.nix { };
        # For the guest (aarch64), cross-compiled: the nested demo's server.
        relay-aarch64 = pkgs.pkgsCross.aarch64-multiplatform.pkgsStatic.callPackage ./nix/relay.nix { };
        image-server = self.lib.mkImage pkgs self.nixosConfigurations.server;
        web = pkgs.callPackage ./nix/web.nix { };
        site = pkgs.callPackage ./nix/site.nix { inherit unkernel image web; };
        # The site without its image (the nested demo serves its own disk as the image).
        site-shell = pkgs.runCommand "nixontab-site-shell" { } ''
          mkdir -p $out/vendor
          cp -r ${web}/. $out/
          chmod -R u+w $out
          ln -s ${unkernel} $out/vendor/unkernel
        '';
        default = site;
      };

      # nix run .   ->  http://127.0.0.1:8080 (PORT=…)
      apps.${system}.default = {
        type = "app";
        program = toString (pkgs.writeShellScript "nixontab" ''
          exec ${self.packages.${system}.relay}/bin/nixontab-relay \
            --site ${self.packages.${system}.site} --listen 127.0.0.1:''${PORT:-8080} "$@"
        '');
      };

      devShells.${system}.default = pkgs.mkShell {
        packages = [ pkgs.nodejs pkgs.bun pkgs.cargo pkgs.rustc ];
      };
    };
}
