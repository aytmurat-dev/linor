#!/usr/bin/env bash
# Installs or updates the relay server on Ubuntu LTS. See README.md.
#   sudo RELAY_HOSTNAME=relay.example.uz CONTACT_EMAIL=admin@example.uz [RELAY_TOKEN=...] ./install.sh
set -euo pipefail

VERSION=1.7.0
case "$(uname -m)" in
  x86_64)
    ARCH=x86_64
    SHA256=5bae9cb4a5cc08a727d2dc8cb1572908daf1311db60daff863b60cb021f53704 ;;
  aarch64)
    ARCH=aarch64
    SHA256=20ce9b66f2f288e6c7ae7debd3db798c9ae0d3a6d2ed3d16d7ef825377062171 ;;
  *) echo "Unsupported processor: $(uname -m)" >&2; exit 1 ;;
esac

: "${RELAY_HOSTNAME:?RELAY_HOSTNAME is not set}"
: "${CONTACT_EMAIL:?CONTACT_EMAIL is not set}"
[[ $EUID -eq 0 ]] || { echo "Run this with sudo" >&2; exit 1; }
[[ $RELAY_HOSTNAME =~ ^[A-Za-z0-9.-]+\.[A-Za-z0-9-]+$ ]] || { echo "Bad RELAY_HOSTNAME" >&2; exit 1; }
[[ $CONTACT_EMAIL =~ ^[A-Za-z0-9._+-]+@[A-Za-z0-9.-]+$ ]] || { echo "Bad CONTACT_EMAIL" >&2; exit 1; }

if [[ -n ${RELAY_TOKEN:-} ]]; then
  [[ $RELAY_TOKEN =~ ^[A-Za-z0-9_-]{16,128}$ ]] || { echo "Bad RELAY_TOKEN" >&2; exit 1; }
  ACCESS="access.shared_token = [\"$RELAY_TOKEN\"]"
else
  ACCESS='access = "everyone"'
fi

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

curl -fsSL -o "$tmp/relay.tgz" \
  "https://github.com/n0-computer/iroh/releases/download/v$VERSION/iroh-relay-v$VERSION-$ARCH-unknown-linux-musl.tar.gz"
echo "$SHA256  $tmp/relay.tgz" | sha256sum --check --quiet
tar -xzf "$tmp/relay.tgz" -C "$tmp" ./iroh-relay

id linor-relay >/dev/null 2>&1 \
  || useradd --system --no-create-home --shell /usr/sbin/nologin linor-relay
# The program that worked stays next to the new one (H09-09).
bin=/usr/local/bin/iroh-relay
if [[ -f $bin ]] && ! cmp -s "$bin" "$tmp/iroh-relay"; then cp -p "$bin" "$bin.prev"; fi
install -m 0755 "$tmp/iroh-relay" "$bin"
install -d -m 0755 /etc/linor-relay
sed -e "s/@RELAY_HOSTNAME@/$RELAY_HOSTNAME/" -e "s/@CONTACT_EMAIL@/$CONTACT_EMAIL/" \
  -e "s/@ACCESS@/$ACCESS/" \
  "$here/relay.toml" > "$tmp/relay.toml"
# What the owner of the server changed by hand is kept (V13SC-07).
config=/etc/linor-relay/relay.toml
if [[ -f $config ]] && ! cmp -s "$config" "$tmp/relay.toml"; then
  cp -p "$config" "$config.bak"
  echo "WARNING: $config is replaced. The old one is $config.bak; compare: diff $config.bak $config" >&2
fi
install -m 0640 -g linor-relay "$tmp/relay.toml" "$config"
install -m 0644 "$here/linor-relay.service" /etc/systemd/system/linor-relay.service

systemctl daemon-reload
systemctl enable linor-relay.service
systemctl restart linor-relay.service
sleep 3
if ! systemctl --no-pager --lines=20 status linor-relay.service; then
  echo "The relay does not run. Back to the version before: README.md, \"Yangilash\"" >&2
  exit 1
fi
