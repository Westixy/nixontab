# Secrets in the guest: asked for when used, never stored on its disk.
#
#   program ──(unix socket)── nixontab-secretd ──(vsock 2:6420)── the page ── nixontabd
#
# A program (himalaya's auth.cmd, git's credential helper, a script) runs
# `nixontab-secret get <name>`. The daemon (root) finds who asks: the first
# process up the chain that is neither a shell nor one of these tools, and
# checks it against nixontab.secrets: a secret is given only to the programs
# declared for it (modules declare theirs). Then it asks the page over vsock;
# the page gets the value from the user's vault (ui/src/vault.ts; the access
# is logged by nixontabd with the program's path) and nothing is written to
# disk. Secrets declared with `file = true` are also written at boot to
# /run/secrets/<name> (tmpfs, 0400, the user's) for programs that only read
# files.
{ config, lib, pkgs, ... }:
let
  cfg = config.nixontab.secrets;

  # The modules' secrets the guest's programs read (A7 in
  # doc/functionnalities/module-marketplace.md): every secret param with
  # `consumers` in a manifest of ui/public/modules/, `mail/{id}` → `mail/*`,
  # its consumers as packages (a consumer is a nixpkgs attribute name). The
  # page allows the same patterns, for the enabled modules (ui/src/guestsecrets.ts).
  modulesDir = ../ui/public/modules;
  manifests = map (id: builtins.fromJSON (builtins.readFile (modulesDir + "/${id}/module.json")))
    (builtins.fromJSON (builtins.readFile (modulesDir + "/index.json"))).modules;
  pattern = s: lib.concatStrings (map (x: if builtins.isList x then "*" else x) (builtins.split "\\{[^}]+}" s));
  english = t: if builtins.isString t then t else t.en;
  fromManifests = lib.listToAttrs (lib.concatMap (m: map (p: {
    name = pattern p.secret;
    value = { description = "${m.id}: ${english p.label}"; programs = map (c: pkgs.${c}) p.consumers; };
  }) (lib.filter (p: p.kind == "secret" && p.consumers != [ ]) m.params)) manifests);
  port = 6420;
  user = "user";

  policy = pkgs.writeText "nixontab-secrets.json" (builtins.toJSON (lib.mapAttrs (name: s: {
    programs = map toString s.programs;
    inherit (s) file;
  }) cfg));

  client = pkgs.writers.writePython3Bin "nixontab-secret" { flakeIgnore = [ "E501" "E302" "E305" ]; } ''
    """nixontab-secret get NAME: a secret's value on stdout (see nix/secrets.nix)."""
    import base64
    import json
    import socket
    import sys

    if len(sys.argv) != 3 or sys.argv[1] != "get":
        sys.exit("usage: nixontab-secret get NAME")
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect("/run/nixontab/secret.sock")
    s.sendall(sys.argv[2].encode() + b"\n")
    reply = json.loads(s.makefile("rb").readline() or b'{"error": "no answer"}')
    if "value" not in reply:
        sys.exit(f"nixontab-secret: {reply.get('error', 'refused')}")
    sys.stdout.buffer.write(base64.b64decode(reply["value"]))
  '';

  # git: `credential.helper = nixontab`; the secret git/<host> is a token, or
  # "username=…\npassword=…".
  gitHelper = pkgs.writeShellScriptBin "git-credential-nixontab" ''
    [ "$1" = get ] || exit 0
    host=
    while IFS='=' read -r k v; do [ -z "$k" ] && break; [ "$k" = host ] && host=$v; done
    [ -n "$host" ] || exit 0
    value=$(${client}/bin/nixontab-secret get "git/$host" 2>/dev/null) || exit 0
    case $value in
      *password=*) printf '%s\n' "$value" ;;
      *) printf 'username=x-access-token\npassword=%s\n' "$value" ;;
    esac
  '';
  secretd = pkgs.writers.writePython3 "nixontab-secretd" { flakeIgnore = [ "E501" "E302" "E305" ]; } ''
    """nixontab-secretd: gives declared secrets to the programs declared for them (nix/secrets.nix)."""
    import fnmatch
    import json
    import os
    import socket
    import struct
    import sys
    import threading

    POLICY = json.load(open("${policy}"))
    SOCK = "/run/nixontab/secret.sock"
    SHELLS = {"bash", "sh", "dash", "zsh", "fish", "env", "nu"}
    TOOLS = ("${client}", "${gitHelper}")
    PORT = ${toString port}

    def proc(pid):
        try:
            exe = os.readlink(f"/proc/{pid}/exe")
        except OSError:
            exe = ""
        try:
            cmd = open(f"/proc/{pid}/cmdline", "rb").read().split(b"\0")
        except OSError:
            cmd = []
        try:
            ppid = int(open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()[1])
        except (OSError, IndexError, ValueError):
            ppid = 0
        return exe, [c.decode(errors="replace") for c in cmd if c], ppid

    def asker(pid):
        """The program that asks: up from the peer, past shells and our tools."""
        for _ in range(32):
            if pid <= 1:
                return ""
            exe, cmd, ppid = proc(pid)
            ours = any(t in os.path.realpath(a) for a in cmd[:2] for t in TOOLS)
            if not ours and os.path.basename(exe) not in SHELLS:
                return exe
            pid = ppid
        return ""

    def rule(name):
        for pattern, r in POLICY.items():
            if fnmatch.fnmatchcase(name, pattern):
                return r
        return None

    def ask_page(name, program):
        s = socket.socket(socket.AF_VSOCK, socket.SOCK_STREAM)
        s.settimeout(60)
        s.connect((socket.VMADDR_CID_HOST, PORT))
        s.sendall(json.dumps({"name": name, "program": program}).encode() + b"\n")
        data = b""
        while not data.endswith(b"\n"):
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
        s.close()
        return json.loads(data or b'{"error": "no answer from the page"}')

    def handle(conn):
        try:
            pid, uid, _ = struct.unpack("3i", conn.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
            name = conn.makefile("rb").readline().decode().strip()
            program = asker(pid)
            r = rule(name)
            if r is None:
                reply = {"error": f"secret {name!r} is not declared (nixontab.secrets)"}
            elif r["programs"] and not any(program.startswith(p + "/") for p in r["programs"]):
                reply = {"error": f"{program or 'this program'} may not read {name!r}"}
            else:
                reply = ask_page(name, f"uid {uid}: {program}")
            conn.sendall(json.dumps(reply).encode() + b"\n")
            print(f"{name} for uid {uid} {program}: {'given' if 'value' in reply else reply.get('error')}", file=sys.stderr, flush=True)
        except Exception as e:
            try:
                conn.sendall(json.dumps({"error": str(e)}).encode() + b"\n")
            except OSError:
                pass
        finally:
            conn.close()

    os.makedirs("/run/nixontab", exist_ok=True)
    if os.path.exists(SOCK):
        os.unlink(SOCK)
    srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    srv.bind(SOCK)
    os.chmod(SOCK, 0o666)
    srv.listen(16)
    while True:
        c, _ = srv.accept()
        threading.Thread(target=handle, args=(c,), daemon=True).start()
  '';

in
{
  options.nixontab.secrets = lib.mkOption {
    description = ''
      The secrets programs of this machine may ask for (nixontab-secret get),
      by name or pattern (fnmatch: "git/*"). Their values live in the
      user's vault (age, nixontabd), never in this configuration.
    '';
    default = { };
    type = lib.types.attrsOf (lib.types.submodule {
      options = {
        description = lib.mkOption { type = lib.types.str; default = ""; };
        programs = lib.mkOption {
          type = lib.types.listOf lib.types.package;
          default = [ ];
          description = "The packages whose programs may read it (empty: any program of the machine).";
        };
        file = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Also written at boot to /run/secrets/<name> (tmpfs, 0400, the user's).";
        };
      };
    });
  };

  config = {
    # The modules' (mail/* for himalaya, ftp/* for lftp…), from their
    # manifests; and git's, not a module yet.
    nixontab.secrets = fromManifests // {
      "git/*" = {
        description = "git over HTTPS: a token for the host (git-credential-nixontab)";
        programs = [ config.programs.git.package ];
      };
    };
    programs.git.enable = true;
    programs.git.config.credential.helper = "nixontab";

    environment.systemPackages = [ client gitHelper pkgs.himalaya ];

    # SSH: the agent is the page's (ui/src/sshagent.ts), the private key never
    # comes here. The user's agent socket is relayed to it over vsock.
    environment.variables.SSH_AUTH_SOCK = "/run/nixontab-ssh/agent.sock";
    programs.ssh.startAgent = false;
    systemd.services.nixontab-ssh-agent = {
      description = "nixontab: the SSH agent (in the page, over vsock)";
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        User = user;
        RuntimeDirectory = "nixontab-ssh";
        RuntimeDirectoryMode = "0700";
        ExecStart = "${pkgs.socat}/bin/socat UNIX-LISTEN:/run/nixontab-ssh/agent.sock,fork,mode=0600 VSOCK-CONNECT:2:6421";
        Restart = "always";
      };
    };

    systemd.services.nixontab-secretd = {
      description = "nixontab: secrets for the guest's programs, from the user's vault";
      wantedBy = [ "multi-user.target" ];
      serviceConfig = { ExecStart = secretd; Restart = "always"; RestartSec = 1; };
    };

    # Secrets programs read as files: written at boot, in memory.
    systemd.services.nixontab-secret-files = lib.mkIf (lib.any (s: s.file) (lib.attrValues cfg)) {
      description = "nixontab: secrets as files in /run/secrets";
      wantedBy = [ "multi-user.target" ];
      after = [ "nixontab-secretd.service" ];
      requires = [ "nixontab-secretd.service" ];
      serviceConfig = { Type = "oneshot"; RemainAfterExit = true; };
      script = lib.concatStrings (lib.mapAttrsToList (name: s: lib.optionalString (s.file && !lib.hasInfix "*" name) ''
        install -d -m 0755 "$(dirname /run/secrets/${name})"
        if ${client}/bin/nixontab-secret get ${lib.escapeShellArg name} > /run/secrets/.tmp; then
          install -m 0400 -o ${user} /run/secrets/.tmp /run/secrets/${name}
        fi
        rm -f /run/secrets/.tmp
      '') cfg);
    };
  };
}
