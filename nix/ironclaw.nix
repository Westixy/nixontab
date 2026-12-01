# IronClaw (github.com/nearai/ironclaw), the agent, in the guest's terminal:
# upstream's static aarch64 musl release (not in nixpkgs). Its LLM calls go
# to llm.internal with the placeholder key of the environment: the server
# adds the user's (doc/ai-modules/agent-ironclaw.md).
{ lib, pkgs, ... }:
let
  version = "1.4.1";
  release = pkgs.stdenvNoCC.mkDerivation {
    pname = "ironclaw-bin";
    inherit version;
    src = pkgs.fetchurl {
      url = "https://github.com/nearai/ironclaw/releases/download/ironclaw-v${version}/ironclaw-aarch64-unknown-linux-musl.tar.gz";
      # = upstream's .sha256 (a809a017…ad096)
      hash = "sha256-qAmgF2hwFIIMl7/VaP5gjiILqKxv7MpX+AfG2Op60JY=";
    };
    sourceRoot = "ironclaw-aarch64-unknown-linux-musl";
    dontConfigure = true;
    dontBuild = true;
    dontStrip = true; # static, as released
    dontPatchELF = true;
    installPhase = ''
      install -Dm755 ironclaw $out/bin/ironclaw
      install -Dm644 -t $out/share/doc/ironclaw README.md CHANGELOG.md LICENSE-APACHE LICENSE-MIT
    '';
    meta = {
      description = "IronClaw, a secure personal AI assistant (NEAR AI)";
      homepage = "https://github.com/nearai/ironclaw";
      license = with lib.licenses; [ asl20 mit ];
      platforms = [ "aarch64-linux" ];
      mainProgram = "ironclaw";
    };
  };

  # Its workspace (the current directory) must not contain its skills: started
  # from the home, it works in ~/ironclaw instead. Quieter logs by default.
  ironclaw = pkgs.writeShellScriptBin "ironclaw" ''
    if [ "$PWD" = "$HOME" ]; then
      mkdir -p "$HOME/ironclaw" && cd "$HOME/ironclaw" || exit 1
    fi
    export RUST_LOG="''${RUST_LOG:-warn}"
    exec ${release}/bin/ironclaw "$@"
  '';

  # First run: onboard it (no OS service: the page's machine starts it when
  # needed), its default model slot on Anthropic through llm.internal. Only
  # when it has no configuration yet: the user's own setup is never touched.
  setup = pkgs.writeShellScript "nixontab-ironclaw-setup" ''
    set -eu
    f="$HOME/.ironclaw/reborn/config.toml"
    [ -e "$f" ] && exit 0
    cd /tmp
    ${release}/bin/ironclaw onboard --no-service < /dev/null > /dev/null
    # Replace the slot onboarding chose (from the environment) by ours.
    ${pkgs.gnused}/bin/sed -i '/^\[llm\.default\]/,/^\[/{/^\[llm\.default\]/d;/^\[/!d}' "$f"
    cat >> "$f" <<'EOF'

[llm.default]
# nixontab: Anthropic through llm.internal; the key is added by the server.
provider_id = "anthropic"
base_url = "http://llm.internal/anthropic"
api_key_env = "ANTHROPIC_API_KEY"
model = "claude-sonnet-5-5"
EOF
  '';
in
{
  environment.systemPackages = [ ironclaw ];

  systemd.services.nixontab-ironclaw-setup = {
    description = "nixontab: IronClaw uses llm.internal";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    serviceConfig = { Type = "oneshot"; User = "user"; RemainAfterExit = true; };
    environment.HOME = "/home/user";
    script = "${setup}";
  };
}
