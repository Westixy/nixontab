#!/usr/bin/env bash
# Redeploy nixontabd and the site to a host without Nix, as the hardened
# service (deploy/nixontab.service): a dedicated `nixontab` user, the binary
# and the site in /opt/nixontab, the state in /var/lib/nixontab.
#
#   ADMIN=<admin username> deploy/redeploy.sh [ssh-host]      (default host: quizz-vps)
#
# What goes over the network is what changed, not the 1.1 GB site:
# - the guest images (most of it) live by id in /opt/nixontab/images/<id>.erofs,
#   uploaded only when that id is missing there, with the previous image as
#   rsync's basis (--fuzzy: only the differences travel); the site's
#   guest/*.erofs are links to them; the 4 newest are kept (rollback);
# - the rest of the site (~50 MB) is synced into a mirror kept on the host
#   (~/nixontab-mirror), then copied into place.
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

# The images: "<file in guest/> <id>" for each manifest.
images=()
for m in "$site"/guest/manifest*.json; do
  id=$(sed -n 's/.*"image": *"\([^"]*\)".*/\1/p' "$m")
  distro=$(sed -n 's/.*"distro": *"\([^"]*\)".*/\1/p' "$m")
  [ -n "$id" ] && [ -n "$distro" ] || { echo "$m: no image id or distro" >&2; exit 1; }
  images+=("$(basename "$distro") $id")
done

echo "== images on $HOST"
# The image store: the deploying user's, readable by the service.
ssh "$HOST" 'sudo install -d -o "$(id -un)" -m 0755 /opt/nixontab/images
# Once: the images of the deployed site, by id (a local copy, nothing uploaded).
for m in /opt/nixontab/site/guest/manifest*.json; do
  [ -f "$m" ] || continue
  id=$(sed -n "s/.*\"image\": *\"\([^\"]*\)\".*/\1/p" "$m")
  f=/opt/nixontab/site/$(sed -n "s/.*\"distro\": *\"\([^\"]*\)\".*/\1/p" "$m")
  if [ -n "$id" ] && [ -f "$f" ] && [ ! -L "$f" ] && [ ! -e "/opt/nixontab/images/$id.erofs" ]; then
    cp "$f" "/opt/nixontab/images/$id.erofs" && echo "kept the deployed $id"
  fi
done'
for entry in "${images[@]}"; do
  read -r file id <<<"$entry"
  if ssh "$HOST" "test -s /opt/nixontab/images/$id.erofs"; then
    echo "$id: already there"
  else
    echo "$id: uploading (differences from the closest image there)"
    # (An interrupted upload waits in .partial/, never under its final name.)
    rsync -L --fuzzy --partial-dir=.partial --chmod=Fu=rw,Fgo=r --info=stats1 \
      "$site/guest/$file" "$HOST:/opt/nixontab/images/$id.erofs"
  fi
done

echo "== site on $HOST (without the images)"
# --checksum: every file out of the Nix store has the same mtime, so size+mtime
# would miss a changed file of the same size; it is cheap without the images.
ssh "$HOST" 'mkdir -p ~/nixontab-mirror ~/nixontab-staging'
rsync -aL --checksum --delete --exclude='/guest/*.erofs' --chmod=Du=rwx,Dgo=rx,Fu=rw,Fgo=r --info=stats1 \
  "$site/" "$HOST:nixontab-mirror/site/"
rsync -L --chmod=u=rwx,go=rx "$bin" "$HOST:nixontab-staging/nixontabd"
rsync deploy/nixontab.service "$HOST:nixontab-staging/nixontab.service"
printf '%s\n' "${images[@]}" | ssh "$HOST" 'cat > ~/nixontab-staging/images'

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

# The new site: the mirror, and links to its images (all present: checked).
new=/opt/nixontab/site.new
sudo rm -rf "$new"
sudo cp -a ~/nixontab-mirror/site "$new"
while read -r file id; do
  test -s "/opt/nixontab/images/$id.erofs" || { echo "image $id is missing" >&2; exit 1; }
  sudo ln -sfn "../../images/$id.erofs" "$new/guest/$file"
done < "$stage/images"
sudo chown -R root:root "$new"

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
sudo mv "$new" /opt/nixontab/site

sudo mv "$unit.new" "$unit"
sudo systemctl daemon-reload
sudo systemctl enable nixontab >/dev/null 2>&1
sudo systemctl restart nixontab

# Old images: the 4 newest stay (the site's and site.old's among them).
ls -t /opt/nixontab/images/*.erofs 2>/dev/null | tail -n +5 | while read -r f; do
  grep -rqs "$(basename "$f" .erofs)" /opt/nixontab/site/guest /opt/nixontab/site.old/guest || rm -f "$f"
done

for i in $(seq 1 30); do
  code=$(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8090/ || true)
  [ "$code" = 200 ] && break
  sleep 1
done
echo "nixontab: $(systemctl is-active nixontab), http $code"
img=$(sed -n 's/.*"distro": *"\([^"]*\)".*/\1/p' /opt/nixontab/site/guest/manifest.json)
echo "image through its link: http $(curl -s -o /dev/null -w '%{http_code}' -r 0-1023 "http://127.0.0.1:8090/$img" || true) (206 expected)"
sudo journalctl -u nixontab -n 15 --no-pager
[ "$code" = 200 ] || { echo "nixontab does not answer: see the log above; rollback below" >&2; }
echo "quizcan.app: $(curl -s -o /dev/null -w '%{http_code}' https://quizcan.app/ || true)"
echo "images: $(du -sh /opt/nixontab/images | cut -f1) in $(ls /opt/nixontab/images | wc -l) files"
cat <<EOF

Rollback:
  sudo cp -a $unit.bak.$ts $unit   # if it exists (first run: the old layout's unit)
  sudo cp -a /opt/nixontab/bin/nixontabd.old /opt/nixontab/bin/nixontabd   # if it exists
  sudo rm -rf /opt/nixontab/site && sudo mv /opt/nixontab/site.old /opt/nixontab/site   # if it exists
  sudo systemctl daemon-reload && sudo systemctl restart nixontab
EOF
REMOTE
