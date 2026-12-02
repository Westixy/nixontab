#!/usr/bin/env bash
# Redeploy the nixontab demo (the bare NixOS in a tab: core/, not Mowgli) to a
# host without Nix, as the hardened service core/deploy/nixontab-relay.service:
# a dedicated `nixontab-relay` user, the binary and the site in
# /opt/nixontab-relay, listening on 127.0.0.1:8091.
#
#   core/deploy/redeploy.sh [ssh-host]      (default host: quizz-vps)
#
# Needs passwordless sudo on the host. The reverse proxy (Caddy, with basic
# auth: the relay is an unauthenticated TCP proxy) is not touched: it must
# proxy nixontab.wagu.lu to 127.0.0.1:8091.
#
# Rollback: printed at the end (the previous unit, binary and site are kept).
set -euo pipefail

HOST=${1:-quizz-vps}
PORT=8091
cd "$(dirname "$0")/.."

echo "== build"
site=$(nix build .#site --no-link --print-out-paths)
bin=$(nix build .#relay-static --no-link --print-out-paths)/bin/nixontab-relay
# Static (musl): no dynamic loader to find on the host.
if grep -qa "ld-linux" "$bin"; then echo "not a static binary: $bin" >&2; exit 1; fi

echo "== upload to $HOST (staging)"
ssh "$HOST" 'mkdir -p ~/nixontab-relay-staging'
# Dereferenced, plain files; unchanged ones are taken from the deployed site (no re-upload).
# --checksum: every file out of the Nix store has the same mtime (1970-01-01T00:00:01),
# so rsync's size+mtime check would take a changed file of the same size from the old site.
copy_dest=()
ssh "$HOST" 'test -d /opt/nixontab-relay/site' && copy_dest=(--copy-dest=/opt/nixontab-relay/site)
rsync -aL --checksum --delete --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r "${copy_dest[@]}" --info=stats1 \
  "$site/" "$HOST:nixontab-relay-staging/site/"
rsync -L --chmod=u=rwx,go=rx "$bin" "$HOST:nixontab-relay-staging/nixontab-relay"
rsync deploy/nixontab-relay.service "$HOST:nixontab-relay-staging/nixontab-relay.service"

echo "== install and restart"
ssh "$HOST" "PORT=$PORT bash -s" <<'REMOTE'
set -euo pipefail
ts=$(date +%Y%m%d-%H%M%S)
stage=~/nixontab-relay-staging
unit=/etc/systemd/system/nixontab-relay.service
opt=/opt/nixontab-relay

id nixontab-relay >/dev/null 2>&1 || sudo useradd --system --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin nixontab-relay
sudo install -d -o root -g root -m 0755 $opt $opt/bin

[ -f "$unit" ] && sudo cp -a "$unit" "$unit.bak.$ts"

# Binary and site, the previous ones kept as .old.
[ -f $opt/bin/nixontab-relay ] && sudo cp -a $opt/bin/nixontab-relay $opt/bin/nixontab-relay.old
sudo install -o root -g root -m 0755 "$stage/nixontab-relay" $opt/bin/nixontab-relay.new
sudo mv $opt/bin/nixontab-relay.new $opt/bin/nixontab-relay
sudo rm -rf $opt/site.old
[ -d $opt/site ] && sudo mv $opt/site $opt/site.old
sudo mv "$stage/site" $opt/site
sudo chown -R root:root $opt/site

sudo install -o root -g root -m 0644 "$stage/nixontab-relay.service" "$unit"
sudo systemctl daemon-reload
sudo systemctl enable nixontab-relay >/dev/null 2>&1
sudo systemctl restart nixontab-relay

for i in $(seq 1 30); do
  code=$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:$PORT/ || true)
  [ "$code" = 200 ] && break
  sleep 1
done
echo "nixontab-relay: $(systemctl is-active nixontab-relay), http $code"
sudo journalctl -u nixontab-relay -n 15 --no-pager
[ "$code" = 200 ] || { echo "nixontab-relay does not answer: see the log above; rollback below" >&2; }
cat <<EOF2

Rollback:
  sudo cp -a $unit.bak.$ts $unit   # if it exists (first run: none; then disable instead)
  sudo cp -a $opt/bin/nixontab-relay.old $opt/bin/nixontab-relay   # if it exists
  sudo rm -rf $opt/site && sudo mv $opt/site.old $opt/site   # if it exists
  sudo systemctl daemon-reload && sudo systemctl restart nixontab-relay
Remove entirely: sudo systemctl disable --now nixontab-relay && sudo rm -rf $opt $unit && sudo userdel nixontab-relay
  (and the nixontab.wagu.lu block from /etc/caddy/Caddyfile, then: sudo systemctl reload caddy)
EOF2
REMOTE
