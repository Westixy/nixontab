# The workbench UI: ui/ (Vite + monaco-vscode-api) -> static bundle. It
# imports nixontab's web library (@nixontab/web: ../.nixontab/web, see
# ui/vite.config.ts): the flake input's source, linked there for the build.
{ lib, buildNpmPackage, nodejs, nixontab }:
buildNpmPackage {
  pname = "nixontab-ui";
  version = "0.1.0";
  inherit nodejs;
  src = lib.cleanSourceWith {
    src = ../ui;
    filter = path: type: !(builtins.elem (baseNameOf path) [ "node_modules" "dist" ]);
  };
  npmDepsHash = "sha256-iUCfS3zhzcpPwwOk/jevoGhkKGuKub9aZ7uoK/rbuyA=";
  npmFlags = [ "--ignore-scripts" ];
  npmBuildScript = "build";
  preBuild = ''
    ln -sfn ${nixontab} ../.nixontab
  '';
  installPhase = ''
    runHook preInstall
    cp -r dist $out
    runHook postInstall
  '';
}
