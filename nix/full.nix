# The full guest: the lean base (nixontab's guest + mowgli.nix) plus what modules bring: the
# guest secrets and the SSH agent (secrets.nix: himalaya for mail), the
# usual tools, Claude Code and IronClaw. Until images are built per user from
# their modules, a user with any module enabled gets this one; a user with
# none gets the lean base (doc/functionnalities/lean-image.md).
{ lib, pkgs, ... }:
{
  imports = [ ./mowgli.nix ./secrets.nix ./ironclaw.nix ];

  environment.systemPackages = with pkgs; [ git vim htop curl claude-code ];
  # As before the lean base: nixos-rebuild, the switch script, nixpkgs in the
  # registry (`nix shell nixpkgs#…` without a download).
  system.disableInstallerTools = false;
  system.switch.enable = true;
  nixpkgs.flake.setNixPath = true;
  nixpkgs.flake.setFlakeRegistry = true;

  # Claude Code in the terminal (the code interface): it talks to llm.internal
  # with the placeholder key of the environment; the server adds the user's
  # (llm-endpoint.md).
  nixpkgs.config.allowUnfreePredicate = pkg: lib.getName pkg == "claude-code";
  # Its first run would ask for a theme, then whether to use the placeholder key
  # (default "No": an OAuth sign-in instead). Approve it, once, in the user's
  # ~/.claude.json (kept: /home persists), without overwriting their settings.
  systemd.services.nixontab-claude-defaults = {
    description = "nixontab: Claude Code uses llm.internal";
    wantedBy = [ "multi-user.target" ];
    serviceConfig = { Type = "oneshot"; User = "user"; RemainAfterExit = true; };
    script = ''
      f=/home/user/.claude.json
      [ -s "$f" ] || echo '{}' > "$f"
      ${pkgs.jq}/bin/jq '.hasCompletedOnboarding = true
        | .theme //= "dark"
        | .customApiKeyResponses.approved = (((.customApiKeyResponses.approved // []) + ["added-by-nixontab"]) | unique)
        | .customApiKeyResponses.rejected = ((.customApiKeyResponses.rejected // []) - ["added-by-nixontab"])
        | .projects["/home/user"].hasTrustDialogAccepted = true' "$f" > "$f.new" && mv "$f.new" "$f"
    '';
  };
}
