# The workbench UI: ui/ (Vite + monaco-vscode-api) -> static bundle.
{ lib, buildNpmPackage, nodejs }:
buildNpmPackage {
  pname = "nixontab-ui";
  version = "0.1.0";
  inherit nodejs;
  src = lib.cleanSourceWith {
    src = ../ui;
    filter = path: type: !(builtins.elem (baseNameOf path) [ "node_modules" "dist" ]);
  };
  npmDepsHash = "sha256-Vsih00z0BrMaB4bL5ByvyZIqayX7jjZ/27wzjVf+Q4Y=";
  npmFlags = [ "--ignore-scripts" ];
  npmBuildScript = "build";
  installPhase = ''
    runHook preInstall
    cp -r dist $out
    runHook postInstall
  '';
}
