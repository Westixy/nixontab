# The demo page (web/demo/): a bare NixOS in a tab, with a terminal.
{ lib, buildNpmPackage, nodejs }:
buildNpmPackage {
  pname = "nixontab-web";
  version = "0.1.0";
  inherit nodejs;
  src = lib.cleanSourceWith {
    src = ../web;
    filter = path: type: !(builtins.elem (baseNameOf path) [ "node_modules" "dist" ]);
  };
  npmDepsHash = "sha256-iR0U+uXJF3oFjNG2rhjXv2kWPnfGeVGG/N2mCfV42AI=";
  npmFlags = [ "--ignore-scripts" ];
  npmBuildScript = "build";
  installPhase = ''
    runHook preInstall
    cp -r dist $out
    runHook postInstall
  '';
}
