# nixontab's bash prompt: a small home-made powerline (nix/prompt.nix).
#
#   ✘ 1  ~/projects/site  ⎇ main  ❄ nix-shell  ❯
#
# Pure bash, no fork per prompt (the CPU is slow): git's branch is read from
# .git/HEAD, the job count from \j. The arrows (U+E0B0) are drawn by the
# terminal (xterm.js custom glyphs), no special font needed.
# NIXONTAB_PROMPT=plain for a plain one; the Linux console gets it too.

# A ref or a commit from a HEAD file.
__nx_head() {
  local head
  read -r head < "$1" || return 1
  if [[ $head == ref:\ refs/heads/* ]]; then REPLY=${head#ref: refs/heads/}; else REPLY=${head:0:7}; fi
}

__nx_git_branch() {
  local d=$PWD line gd
  while :; do
    if [[ -f $d/.git/HEAD ]]; then
      __nx_head "$d/.git/HEAD"; return
    elif [[ -f $d/.git ]]; then  # a worktree or a submodule: "gitdir: <path>"
      read -r line < "$d/.git" || return 1
      gd=${line#gitdir: }
      [[ $gd == /* ]] || gd=$d/$gd
      [[ -f $gd/HEAD ]] && __nx_head "$gd/HEAD"; return
    fi
    [[ -z $d || $d == / ]] && return 1
    d=${d%/*}
  done
}

# The directory, the last three parts at most.
__nx_cwd() {
  local p=${PWD/#$HOME/\~} IFS=/ parts
  read -ra parts <<< "$p"
  (( ${#parts[@]} > 4 )) && p="…/${parts[*]: -3}"
  REPLY=$p
}

# Text that goes into PS1 literally (a directory named $(…) must not run).
__nx_esc() {
  local s=${1//\\/\\\\}
  s=${s//\$/\\\$}
  REPLY=${s//\`/\\\`}
}

__nx_prompt() {
  local status=$?
  if [[ $NIXONTAB_PROMPT == plain || $TERM == linux || $TERM == dumb ]]; then
    PS1='\u@\h:\w\$ '
    return
  fi
  local -a bg fg text
  __nx_add() { bg+=("$1"); fg+=("$2"); __nx_esc "$3"; text+=(" $REPLY "); }

  (( status != 0 )) && __nx_add 160 231 "✘ $status"
  (( EUID == 0 )) && __nx_add 124 231 root
  [[ -n $SSH_CONNECTION ]] && __nx_add 238 250 "${HOSTNAME%%.*}"
  __nx_cwd; __nx_add 31 231 "$REPLY"
  __nx_git_branch && __nx_add 236 114 "⎇ $REPLY"
  [[ -n $IN_NIX_SHELL ]] && __nx_add 24 153 "❄ ${name:-nix-shell}"
  local jobs='\j'; jobs=${jobs@P}
  (( jobs > 0 )) && __nx_add 58 230 "⚙ $jobs"

  local out='' i n=${#bg[@]}
  for (( i = 0; i < n; i++ )); do
    out+="\[\e[48;5;${bg[i]}m\e[38;5;${fg[i]}m\]${text[i]}"
    if (( i + 1 < n )); then
      out+="\[\e[48;5;${bg[i+1]}m\e[38;5;${bg[i]}m\]"$'\ue0b0'
    else
      out+="\[\e[0m\e[38;5;${bg[i]}m\]"$'\ue0b0'"\[\e[0m\]"
    fi
  done
  local mark='❯'; (( EUID == 0 )) && mark='#'
  PS1="${out} ${mark} "
}

PROMPT_COMMAND="__nx_prompt${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
