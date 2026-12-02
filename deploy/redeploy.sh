#!/usr/bin/env bash
# Redeploy nixontabd and the site to a host without Nix, as the hardened
# service (deploy/nixontab.service): a dedicated `nixontab` user, the binary
# and the site in /opt/nixontab, the state in /var/lib/nixontab.
#
#   ADMIN=<admin username> deploy/redeploy.sh [ssh-host]      (default host: quizz-vps)
#
# The first run moves an older layout (~/nixontab/{bin,site,state}, the
# service run as the login user) over: the state is copied (the old one is
# kept, and a tarball of it), the unit file is backed up. Needs passwordless
# sudo on the host. The reverse proxy (Caddy, basic auth) is not touched: it
# must keep proxying to 127.0.0.1:8090.
#
# Rollback: printed at the end (the previous unit, binary and site are kept).
set -euo pipefail

HOST=${1:-quizz-vps}
: "${ADMIN:?set ADMIN to the admin username (it gets --admin)}"
cd "$(dirname "$0")/.."

echo "== build"
site=$(nix build .#site --no-link --print-out-paths)
bin=$(nix build .#server-static --no-link --print-out-paths)/bin/nixontabd
# Static (musl): no dynamic loader to find on the host.
if grep -qa "ld-linux" "$bin"; then echo "not a static binary: $bin" >&2; exit 1; fi

echo "== upload to $HOST (staging)"
remote_home=$(ssh "$HOST" 'echo $HOME')
ssh "$HOST" 'mkdir -p ~/nixontab-staging'
# Dereferenced, plain files; unchanged ones are taken from the deployed site (no re-upload).
# --checksum: every file out of the Nix store has the same mtime (1970-01-01T00:00:01),
# so rsync's size+mtime check would take a changed file of the same size
# (index.html, a guest image…) from the old site.
copy_from=/opt/nixontab/site
ssh "$HOST" "test -d $copy_from" || copy_from="$remote_home/nixontab/site"
rsync -aL --checksum --delete --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r --copy-dest="$copy_from" --info=stats1 \
  "$site/" "$HOST:nixontab-staging/site/"
rsync -L --chmod=u=rwx,go=rx "$bin" "$HOST:nixontab-staging/nixontabd"
rsync deploy/nixontab.service "$HOST:nixontab-staging/nixontab.service"

echo "== install and restart"
ssh "$HOST" "ADMIN='$ADMIN' bash -s" <<'REMOTE'
set -euo pipefail
ts=$(date +%Y%m%d-%H%M%S)
stage=~/nixontab-staging
unit=/etc/systemd/system/nixontab.service

id nixontab >/dev/null 2>&1 || sudo useradd --system --home-dir /var/lib/nixontab --shell /usr/sbin/nologin nixontab
sudo install -d -o root -g root -m 0755 /opt/nixontab /opt/nixontab/bin

# The unit: ours, with the admin's name.
[ -f "$unit" ] && sudo cp -a "$unit" "$unit.bak.$ts"
sed "s/--admin admin\$/--admin $ADMIN/" "$stage/nixontab.service" | sudo tee "$unit.new" >/dev/null
grep -q -- "--admin $ADMIN\$" "$unit.new" || { echo "the unit's --admin was not set" >&2; exit 1; }

sudo systemctl stop nixontab || true

# The state: moved once from the old layout (kept there, and as a tarball).
if ! sudo test -f /var/lib/nixontab/server-key.txt; then
  if [ -f ~/nixontab/state/server-key.txt ]; then
    tar czf ~/nixontab-state-$ts.tgz -C ~/nixontab state
    chmod 600 ~/nixontab-state-$ts.tgz
    sudo install -d -o nixontab -g nixontab -m 0700 /var/lib/nixontab
    sudo cp -a ~/nixontab/state/. /var/lib/nixontab/
    echo "state copied from ~/nixontab/state (backup: ~/nixontab-state-$ts.tgz)"
  fi
fi
sudo install -d -o nixontab -g nixontab -m 0700 /var/lib/nixontab
sudo chown -R nixontab:nixontab /var/lib/nixontab

# Binary and site, the previous ones kept as .old.
[ -f /opt/nixontab/bin/nixontabd ] && sudo cp -a /opt/nixontab/bin/nixontabd /opt/nixontab/bin/nixontabd.old
sudo install -o root -g root -m 0755 "$stage/nixontabd" /opt/nixontab/bin/nixontabd
sudo rm -rf /opt/nixontab/site.old
[ -d /opt/nixontab/site ] && sudo mv /opt/nixontab/site /opt/nixontab/site.old
sudo mv "$stage/site" /opt/nixontab/site
sudo chown -R root:root /opt/nixontab/site

sudo mv "$unit.new" "$unit"
sudo systemctl daemon-reload
sudo systemctl enable nixontab >/dev/null 2>&1
sudo systemctl restart nixontab

for i in $(seq 1 30); do
  code=$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8090/ || true)
  [ "$code" = 200 ] && break
  sleep 1
done
echo "nixontab: $(systemctl is-active nixontab), http $code"
sudo journalctl -u nixontab -n 15 --no-pager
[ "$code" = 200 ] || { echo "nixontab does not answer: see the log above; rollback below" >&2; }
echo "quizcan.app: $(curl -s -o /dev/null -w '%{http_code}' https://quizcan.app/ || true)"
cat <<EOF

Rollback:
  sudo cp -a $unit.bak.$ts $unit   # if it exists (first run: the old layout's unit)
  sudo cp -a /opt/nixontab/bin/nixontabd.old /opt/nixontab/bin/nixontabd   # if it exists
  sudo rm -rf /opt/nixontab/site && sudo mv /opt/nixontab/site.old /opt/nixontab/site   # if it exists
  sudo systemctl daemon-reload && sudo systemctl restart nixontab
Once it is fine, the old layout can go: ~/nixontab (it still holds a copy of the state and the server key).
EOF
REMOTE
