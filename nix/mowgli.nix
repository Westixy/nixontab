# Mowgli on nixontab's guest: what every Mowgli machine adds to the bare
# NixOS (nixontab's nixosModules.guest), lean or full (full.nix).
{ ... }:
{
  # The LLM endpoint: nixontabd answers it over the page's WISP connection
  # (nixontab's relay, an internal host: server/src/llm.rs) and adds the
  # user's key. The guest never holds it.
  networking.hosts."192.0.2.80" = [ "llm.internal" ];
  environment.variables = {
    ANTHROPIC_BASE_URL = "http://llm.internal/anthropic";
    ANTHROPIC_API_KEY = "added-by-nixontab";
    OPENAI_BASE_URL = "http://llm.internal/openai/v1";
    OPENAI_API_KEY = "added-by-nixontab";
    # Claude Code (full.nix): the image is its version; nothing else leaves but the API.
    DISABLE_AUTOUPDATER = "1";
    CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC = "1";
  };

  # "My secrets" as environment variables (ui/src/customsecrets.ts): written by
  # the page at each session start, sourced by every login shell.
  environment.extraInit = ''
    if [ -r /run/nixontab/user-env ]; then . /run/nixontab/user-env; fi
  '';

  # A message of the day when a terminal opens (Baloo says hello).
  programs.bash.interactiveShellInit = builtins.readFile ./motd.bash;
}
