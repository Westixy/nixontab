# nixontab's message of the day (nix/prompt.nix): shown once when a terminal
# opens (an interactive login bash), not in subshells nor in the agents' exec.
# Pure bash, files read with builtins (the CPU is slow).
# Off: NIXONTAB_MOTD=off, or `touch ~/.hushlogin`.

__nx_motd() {
  [[ $NIXONTAB_MOTD == off || -e $HOME/.hushlogin || $TERM == dumb ]] && return
  local cfg=$HOME/.session-config/session.json json='' lang=en
  [[ -r $cfg ]] && read -rd '' json < "$cfg"
  [[ $json =~ \"language\":\ *\"fr\" ]] && lang=fr

  # The machine: system, CPUs, memory, whether it is kept.
  local line k v ver='' cpus=0 mem=0 keep
  while IFS='=' read -r k v; do [[ $k == VERSION_ID ]] && ver=${v//\"/}; done < /etc/os-release
  while read -r line; do [[ $line == processor* ]] && (( cpus++ )); done < /proc/cpuinfo
  while read -r k v _; do [[ $k == MemTotal: ]] && { mem=$(( (v + 524288) / 1048576 )); break; }; done < /proc/meminfo
  # A word in the user's language, without a subshell.
  t() { if [[ $lang == fr ]]; then REPLY=$2; else REPLY=$1; fi; }
  if [[ $json =~ \"persistence\":\ *\"memory\" ]]; then
    t 'throwaway: nothing is kept' 'jetable : rien n'"'"'est gardé'
  else
    t '~ is kept' '~ est gardé'
  fi
  keep=$REPLY

  # What the modules bring (index.md: one "- **Name** — …" line each).
  local mods=() idx=$HOME/.session-config/index.md
  if [[ -r $idx ]]; then
    while read -r line; do
      [[ $line =~ ^-\ \*\*([^*]+)\*\* ]] && mods+=("${BASH_REMATCH[1]}")
    done < "$idx"
  fi

  local tips_en=(
    'nix shell nixpkgs#cowsay -c cowsay hi  — a tool for one go, nothing installed'
    'ls ~/.session-config  — what this machine is configured with'
    'cd - · ctrl-r · alt-.  — back, search history, last argument'
    'NIXONTAB_PROMPT=plain  — a plain prompt, if the arrows bother you'
    'python3 -m http.server 3000  — a web server, openable in a window'
    'nixontab-secret get <name>  — a secret, for the programs allowed to'
  )
  local tips_fr=(
    'nix shell nixpkgs#cowsay -c cowsay salut  — un outil pour une fois, rien d'"'"'installé'
    'ls ~/.session-config  — ce avec quoi la machine est configurée'
    'cd - · ctrl-r · alt-.  — revenir, chercher l'"'"'historique, dernier argument'
    'NIXONTAB_PROMPT=plain  — un prompt simple, si les flèches gênent'
    'python3 -m http.server 3000  — un serveur web, à ouvrir dans une fenêtre'
    'nixontab-secret get <nom>  — un secret, pour les programmes qui y ont droit'
  )
  local -n tips=tips_$lang
  local tip=${tips[RANDOM % ${#tips[@]}]}

  local g=$'\e[38;5;114m' d=$'\e[38;5;245m' b=$'\e[1m' c=$'\e[38;5;81m' y=$'\e[38;5;222m' r=$'\e[0m'
  local hello tlabel none list='' m
  t 'Welcome to the jungle' 'Bienvenue dans la jungle'; hello=$REPLY
  t 'tip' 'astuce'; tlabel=$REPLY
  t 'none yet (Settings › Connections)' 'aucun pour l'"'"'instant (Réglages › Connexions)'; none=$REPLY
  for m in "${mods[@]}"; do list+=${list:+ · }$m; done

  # Baloo says hello.
  printf '%s\n' \
    "" \
    "  ${y}ʕ•ᴥ•ʔ${r}  ${b}Mowgli${r} ${d}· nixontab${r}   ${g}${hello}, ${b}${USER}${r}" \
    "         ${d}NixOS ${ver} · aarch64 · ${cpus} CPU · ${mem} GiB · ${keep}${r}" \
    "         ${d}modules:${r} ${c}${list:-$none}${r}" \
    "" \
    "  ${d}${tlabel} ›${r} ${tip}" \
    ""
}

if [[ $- == *i* ]] && shopt -q login_shell && [[ -z $__nx_motd_shown ]]; then
  export __nx_motd_shown=1
  __nx_motd
fi
unset -f __nx_motd t
